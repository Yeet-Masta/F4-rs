//! Random commands for the bodies of the owner's meshes.

use std::{
    array,
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    hkx::{Packfile, Value},
    nif::{Block, Nif},
};
use f4_oracle::{data, game::game};
use f4_physics::{
    BodyKey, Change, Engine, Filter, Layers, METER, Material, Motion, Physics, Pose, Shape, SystemKey, Velocity,
    engine::{
        Pivot, Space, Start, Waking, Weighing, body::Activity, grid::Box16, islands::IslandKey, properties::Properties,
        quality::Quality,
    },
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use super::original::{self, Body, Collision, Number, Scheduled, World, half};

/// A mesh's bodies for both worlds.
struct Sample {
    ours: f4_physics::System,
    theirs: Collision,
}

/// Bodies of the owner's meshes: some that never move, and all others of each `every`-th mesh.
fn samples(game: &f4_oracle::game::Game, every: usize) -> [Vec<Sample>; 2] {
    const MOST_FIXED: usize = 60;
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let [mut fixed, mut moving] = [(); 2].map(|()| Vec::new());
    let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    for entry in archive.entries().iter().filter(is_mesh).step_by(every) {
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let mut ours = collision::system(&system.data).unwrap();
            add_held_centers(&system.data, &mut ours);
            let is_moving = ours.bodies.iter().any(|body| body.motion != Motion::Fixed);
            if is_moving || fixed.len() < MOST_FIXED {
                let sample = Sample { ours, theirs: Collision::load(game, &system.data) };
                if is_moving { &mut moving } else { &mut fixed }.push(sample);
            }
        }
    }
    [fixed, moving]
}

/// Adds the centers of bodies that only the game moves. `f4_scene` leaves them out, as they have no mass.
fn add_held_centers(data: &[u8], system: &mut f4_physics::System) {
    let file = Packfile::read(data).unwrap();
    let found = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")).unwrap();
    let list = |name: &str| found.get(name).unwrap().as_list().unwrap();
    let held = system.bodies.iter_mut().zip(list("bodyCinfos").iter());
    for (body, known) in held.filter(|(body, _)| body.motion == Motion::Keyframed) {
        let motion = known.as_object().unwrap().get("motionId").unwrap().as_integer().unwrap();
        let motion = list("motionCinfos").get(motion as usize).unwrap().as_object().unwrap();
        let center = motion.get("centerOfMassWorld").unwrap().as_vector().unwrap().truncate();
        let Some(Value::Quaternion(axes)) = motion.get("orientation") else { panic!("no orientation") };
        let back = body.pose.rotation.inverse();
        body.mass.center = back * (center * METER - body.pose.position);
        body.mass.axes = back * axes;
    }
}

const WEIGHINGS: [Weighing; 2] = [Weighing::Anew, Weighing::Keep];

/// The number that the original has for it. It also can take the weight of a body away from that of the others, which is
/// less exact, as it keeps both with 8 bits.
fn original_weighing(weighing: Weighing) -> i32 {
    match weighing {
        Weighing::Anew => 0,
        Weighing::Keep => 2,
    }
}

/// Both worlds, with the same bodies.
struct Both<'a> {
    ours: Engine,
    theirs: World<'a>,
    systems: Vec<(SystemKey, original::System)>,
    /// What was done, for messages.
    done: Vec<String>,
    /// The bodies whose shape is one solid piece.
    solid: Vec<BodyKey>,
    /// Those to which the test gave a motion with other properties than we do.
    remade: Vec<BodyKey>,
    /// How dense each body is by its file, compared with its shape.
    densities: BTreeMap<BodyKey, f32>,
    /// Whether bodies were put together. Their centers come from masses with 8 bits then.
    is_weighed: bool,
}

/// The number that the original gives a body or a motion.
fn number(key: impl Key) -> Number {
    key.data().as_ffi() as u32
}

/// Any layers, as bodies without a group collide with everything.
fn layers() -> Layers {
    Layers { collides: [u64::MAX; 64], triggers: 0 }
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

/// A place in a room of some meters, so that bodies come near each other.
fn any_pose(random: &mut Random) -> Pose {
    Pose { position: any_vector(random) * 4.0 * METER, rotation: any_rotation(random) }
}

impl<'a> Both<'a> {
    fn new(game: &'a f4_oracle::game::Game) -> Self {
        // The world of the test has Havok's own size.
        let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
        let (ours, theirs) = (Engine::new(layers(), space), World::new(game));
        Self {
            ours,
            theirs,
            systems: Vec::new(),
            done: Vec::new(),
            solid: Vec::new(),
            remade: Vec::new(),
            densities: BTreeMap::new(),
            is_weighed: false,
        }
    }

    fn add(&mut self, sample: &Sample, pose: Pose, start: Start) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        let ours = self.ours.add_as(&sample.ours, &place, start);
        let first = self.ours.bodies(ours).first().and_then(|&body| self.ours.world().filter(body));
        let group = first.map_or(0, |filter| filter.group);
        let theirs = self.theirs.add(sample.theirs, pose, group, start == Start::Resting);
        self.done.push(format!("add {start:?}: {:?}", theirs.bodies()));
        let is_solid = |body: &f4_physics::Body| !matches!(*body.shape, Shape::Mesh(_) | Shape::Compound(_));
        let bodies = self.ours.bodies(ours).iter().zip(&sample.ours.bodies);
        self.solid.extend(bodies.filter(|(_, body)| is_solid(body)).map(|(key, _)| *key));
        for &key in self.ours.bodies(ours) {
            let motion = self.theirs.motion(self.theirs.body(number(key)).motion);
            self.densities.insert(key, motion.center.0[0].w);
        }
        self.systems.push((ours, theirs));
    }

    fn bodies(&self) -> Vec<BodyKey> {
        self.systems.iter().flat_map(|(system, _)| self.ours.bodies(*system)).copied().collect()
    }

    /// Lets the game find neighbors where they are now, as we do.
    fn refresh(&mut self) {
        let is_added = |key: &BodyKey| self.ours.details(*key).is_some_and(|body| body.is_added);
        let added: Vec<_> = self.bodies().into_iter().filter(is_added).map(number).collect();
        self.theirs.refresh(&added);
    }

    /// Says what is different, with all that was done before.
    #[track_caller]
    fn same<T: PartialEq + Debug>(&self, what: &str, ours: T, theirs: T) {
        assert!(ours == theirs, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    #[track_caller]
    fn close(&self, what: &str, ours: Vec3, theirs: Vec3, tolerance: f32) {
        // Without a limit, both are infinite or NaN.
        let is_close = ours.abs_diff_eq(theirs, tolerance * theirs.length().max(1.0));
        assert!(is_close, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    /// Whether two numbers are the same, or the next ones to each other.
    #[track_caller]
    fn near(&self, what: &str, ours: impl Into<i64>, theirs: impl Into<i64>, steps: i64) {
        let (ours, theirs) = (ours.into(), theirs.into());
        assert!((ours - theirs).abs() <= steps, "{what}: ours {ours}, theirs {theirs}\nafter {:#?}", self.done);
    }

    /// Compares all that both know.
    fn compare(&mut self) {
        for (system, theirs) in &self.systems {
            self.same(
                "numbers",
                self.ours.bodies(*system).iter().map(|key| number(*key)).collect(),
                theirs.bodies().to_vec(),
            );
        }
        for key in self.bodies() {
            self.compare_body(key);
            self.compare_motion(key);
        }
        self.compare_lists();
    }

    fn compare_body(&mut self, key: BodyKey) {
        let (ours, theirs) = (self.ours.details(key).unwrap(), self.theirs.body(number(key)));
        let name = |what: &str| format!("{what} of body {}", number(key));
        let place = theirs.place.transform();
        // A rotation is kept in steps of 1/30,000 for each of its four numbers. Where the last digits decide about a step,
        // one such rotation comes between a turned body and its motion, and two between bodies that are held together.
        let tolerance = 4e-4;
        let arm = if self.is_weighed { ours.center.length() } else { 0.0 };
        self.close(&name("position"), ours.place.position, place.translation, 5e-4 + tolerance * arm);
        for axis in 0..3 {
            self.close(&name("rotation"), ours.place.rotation.col(axis), place.rotation.col(axis), tolerance);
        }
        let motion = self.ours.motion(key);
        let flags = [
            (Body::STATIC, motion.is_none()),
            (Body::DYNAMIC, motion.is_some()),
            (Body::KEYFRAMED, motion.is_some_and(|motion| motion.is_keyframed())),
            (Body::ACTIVE, matches!(ours.activity, Activity::Awake(_))),
            (Body::NEEDS_CONTACTS, ours.needs_contacts),
            (Body::DROPS_CONTACTS, ours.drops_contacts),
            (Body::NEW_BOUNDS, ours.has_new_bounds),
        ];
        for (flag, ours) in flags {
            self.same(&name(&format!("flag {flag:#x}")), ours, theirs.flags & flag != 0);
        }
        self.same(&name("filter"), original::bits(self.ours.world().filter(key).unwrap()), theirs.filter);
        self.same(&name("care"), ours.quality.priority(), u32::from(theirs.quality) * 10);
        self.close(&name("margin"), Vec3::splat(ours.margin), Vec3::splat(theirs.place.0[3].w), 1e-6);
        self.near(&name("turn"), ours.drift.turned, theirs.turned, 1);
        self.near(&name("way"), ours.drift.moved, theirs.moved, 2);
        self.close(&name("center"), ours.center, theirs.place.center(), if self.is_weighed { 2e-3 } else { 5e-4 });
        // The same rotation can be written with the other sign.
        let axes = Quat::from_array(theirs.axes.map(|part| (f32::from(part) - 32_768.0) / 30_000.0)).normalize();
        // Where two axes are equally hard to turn around, any between them will do for what was weighed anew.
        let is_close = self.is_weighed || ours.axes.get().dot(axes).abs() > 1.0 - 1e-6;
        assert!(is_close, "{}: {:?} and {axes:?}\nafter {:#?}", name("axes"), ours.axes.get(), self.done);
        self.compare_bounds(key);
    }

    /// Compares the boxes, which are as large as in the game for solid shapes only.
    fn compare_bounds(&mut self, key: BodyKey) {
        let (ours, theirs) = (self.ours.details(key).unwrap(), self.theirs.body(number(key)));
        let name = |what: &str| format!("{what} of body {}", number(key));
        let is_empty = |bounds: Box16| bounds == Box16::EMPTY;
        self.same(
            &name("old bounds"),
            is_empty(ours.last_bounds),
            self.theirs.last_bounds(number(key))[0][0] == u16::MAX,
        );
        self.same(&name("bounds"), is_empty(ours.bounds), theirs.bounds[0][0] == u16::MAX);
        if !self.is_solid(key) {
            return;
        }
        let last = (ours.last_bounds, self.theirs.last_bounds(number(key)));
        for axis in 0..3 {
            self.near(&name("old low bounds"), last.0.min[axis], last.1[0][axis], 2);
            self.near(&name("old high bounds"), last.0.max[axis], last.1[1][axis], 2);
        }
        self.close(&name("radius"), Vec3::splat(ours.radius), Vec3::splat(half(theirs.radius)), 1.0 / 64.0);
        // Masses are rounded to about half a percent, and so is how fast a hit makes something.
        self.near(&name("reach"), ours.drift.reach, theirs.reach, 12 + i64::from(theirs.reach / 128));
        for axis in 0..3 {
            self.near(&name("low bounds"), ours.bounds.min[axis], theirs.bounds[0][axis], 2);
            self.near(&name("high bounds"), ours.bounds.max[axis], theirs.bounds[1][axis], 2);
        }
    }

    fn is_solid(&self, key: BodyKey) -> bool {
        self.solid.contains(&key)
    }

    fn compare_motion(&mut self, key: BodyKey) {
        let theirs = self.theirs.body(number(key)).motion;
        let Some(ours) = self.ours.motion(key) else { return self.same("motion", 0, theirs) };
        let (rest, theirs) = (self.theirs.rest_of(theirs), self.theirs.motion(theirs));
        let name = |what: &str| format!("{what} of the motion of {}", number(key));
        self.close(&name("center"), ours.center, theirs.center.vector(), if self.is_weighed { 2e-3 } else { 5e-4 });
        let speed = ours.speed();
        let axes = theirs.axes.rotation();
        let tolerance = if self.is_weighed { 0.03 } else { 3e-3 };
        let [velocity, spin] = self.theirs.speed(number(key));
        let state = self.ours.body(key).unwrap().velocity;
        self.close(&name("velocity in units of the game"), state.linear / METER, velocity, tolerance);
        self.close(&name("spin in the world"), state.angular, spin, tolerance);
        let point = theirs.center.vector() + Vec3::new(0.5, -1.0, 0.25);
        let velocity = self.theirs.velocity_at(&theirs, point);
        self.close(&name("velocity of a point"), ours.velocity_at(point), velocity, tolerance * 3.0);
        self.close(
            &name("velocity"),
            speed.linear,
            theirs.velocity.vector(),
            if self.is_weighed { 0.02 } else { 2e-3 },
        );
        self.close(
            &name("spin"),
            speed.angular,
            axes * theirs.spin.vector(),
            if self.is_weighed { 0.03 } else { 3e-3 },
        );
        self.close(&name("last velocity"), ours.last_velocity, theirs.last_velocity.vector(), 2e-3);
        self.close(&name("last spin"), ours.axes * ours.last_spin, axes * theirs.last_spin.vector(), 3e-3);
        self.close(&name("expected velocity"), ours.expected_velocity, theirs.expected.map(half).into(), 1e-6);
        let inertia = |axes: Quat, inverse: Vec3| {
            let axes = Mat3::from_quat(axes);
            axes * Mat3::from_diagonal(inverse) * axes.transpose()
        };
        let [x, y, z, inverse_mass] = theirs.inverse.map(half);
        let (one, other) = (inertia(ours.axes, ours.inverse_inertia), inertia(axes, Vec3::new(x, y, z)));
        for axis in 0..3 {
            let size = x.max(y).max(z).max(1e-6);
            self.close(
                &name("inertia"),
                one.col(axis) / size,
                other.col(axis) / size,
                if self.is_weighed { 0.03 } else { 0.012 },
            );
        }
        self.close(
            &name("mass"),
            Vec3::splat(ours.inverse_mass / inverse_mass.max(1e-6)),
            Vec3::splat(inverse_mass / inverse_mass.max(1e-6)),
            0.008,
        );
        if !self.remade.contains(&key) {
            let f4_physics::engine::properties::Properties { gravity, top_speed, damping, calm_speed, calming } =
                ours.properties;
            let (fastest, damping) = ([top_speed.linear, top_speed.angular], [damping.linear, damping.angular]);
            let ours = [gravity, fastest[0], fastest[1], damping[0], damping[1], calm_speed, calming];
            let theirs = self.theirs.properties(&theirs);
            let is_close = ours.iter().zip(&theirs).all(|(ours, theirs)| (ours - theirs).abs() <= theirs * 1e-5);
            assert!(is_close, "{}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", name("properties"), self.done);
        }
        self.same(&name("cell"), ours.cell, theirs.cell);
        // The first place in each cell stands for all that never moves.
        self.same(&name("place"), ours.place.map_or(original::NONE, |place| place as u32 + 1), theirs.index);
        self.same(&name("rest"), [ours.rest.steps, ours.rest.sights.unwrap_or(u8::MAX)], rest);
        let mut ring = vec![theirs.first];
        loop {
            let next = self.theirs.body(*ring.last().unwrap()).next;
            if next == ring[0] {
                break;
            }
            ring.push(next);
        }
        self.same(&name("bodies"), ours.bodies.iter().map(|key| number(*key)).collect(), ring);
    }

    fn compare_lists(&self) {
        let numbers = |keys: &[BodyKey]| keys.iter().map(|key| number(*key)).collect::<Vec<_>>();
        self.same("awake", numbers(self.ours.awake()), self.theirs.list::<Number>(original::lists::ACTIVE).to_vec());
        for (index, (_, motions)) in self.ours.cells().enumerate() {
            let motions = motions.iter().map(|key| number(*key)).collect::<Vec<_>>();
            self.same("motions in a cell", motions, self.theirs.cell(index)[1..].to_vec());
        }
        let ours = self.ours.todo().iter().map(|todo| {
            let bit = |is_set: bool, bit: u16| if is_set { bit } else { 0 };
            let bits = bit(todo.contacts, Scheduled::CONTACTS) | bit(todo.weight, Scheduled::WEIGHT);
            (number(todo.body), bits | bit(todo.is_gone, Scheduled::GONE))
        });
        let theirs = self.theirs.list::<Scheduled>(original::lists::SCHEDULED).iter();
        // What was done stays in the list until the end of the step.
        let theirs = theirs.filter(|todo| todo.bits != 0).map(|todo| (todo.body, todo.bits));
        self.same("what is to do", ours.collect::<Vec<_>>(), theirs.collect());
        let pairs: Vec<_> = self.ours.new_pairs().iter().map(|pair| pair.map(number)).collect();
        self.same("new pairs", pairs, self.theirs.new_pairs().to_vec());
        self.compare_islands();
    }

    /// Compares which bodies rest together. Islands that are connected count as one.
    fn compare_islands(&self) {
        let [mut ours, mut theirs] = [(); 2].map(|()| BTreeMap::<u32, (bool, Vec<Number>)>::new());
        let mut first_of_ours = BTreeMap::new();
        for key in self.bodies() {
            let body = self.ours.details(key).unwrap();
            let Activity::Resting(island) = body.activity else { continue };
            if body.motion.is_none() {
                continue;
            }
            let first = self.ours.islands().first(island);
            let first = *first_of_ours.entry(first).or_insert(number(key));
            let entry = ours.entry(first).or_default();
            entry.0 |= self.ours.islands().is_marked(island);
            entry.1.push(number(key));
        }
        let mut first_of_theirs = BTreeMap::new();
        for key in self.bodies() {
            let body = self.theirs.body(number(key));
            if body.index == original::NONE || body.flags & (Body::ACTIVE | Body::STATIC) != 0 {
                continue;
            }
            let island = self.theirs.island(body.index);
            assert!(island.bodies.contains(&number(key)));
            let first = *first_of_theirs.entry(island.first).or_insert(number(key));
            let entry = theirs.entry(first).or_default();
            entry.0 |= island.is_marked;
            entry.1.push(number(key));
        }
        self.same("what rests together", ours, theirs);
    }

    /// Compares the speed that a body got from a hit which gives a `point` of it the velocity `wanted`. Then both get the
    /// same one, as the difference would only grow.
    ///
    /// For things that turn much more easily around one axis than around the others, the result depends on the last digits
    /// of the inverse of a matrix. The game's own are some percent off then, and ours have to be at least as good.
    fn meet_speed(&mut self, key: BodyKey, point: Vec3, wanted: Vec3, spin: Vec3) {
        const THIN: f32 = 50.0;
        let Some(motion) = self.ours.motion(key) else { return };
        let (ours, error) = (motion.speed(), motion.velocity_at(point).distance(wanted));
        let theirs = self.theirs.motion(self.theirs.body(number(key)).motion);
        let (velocity, turn) = (theirs.velocity.vector(), theirs.axes.rotation() * theirs.spin.vector());
        // No hit changes how something moves that only the game does.
        let is_held = motion.is_keyframed();
        let their_error = (turn.cross(point - theirs.center.vector()) + velocity).distance(wanted);
        let [error, their_error] = if is_held { [0.0; 2] } else { [error, their_error] };
        self.close("error of a velocity", Vec3::splat(error), Vec3::ZERO, their_error.max(0.02));
        let [x, y, z, _] = theirs.inverse.map(half);
        if x.max(y).max(z) <= x.min(y).min(z) * THIN {
            self.close("velocity by a point", ours.linear, velocity, 0.01 + 2.0 * their_error);
            self.close("spin by a point", ours.angular, turn, 0.05 + 2.0 * their_error);
        }
        self.ours.change(key, Change::Velocity(Velocity { linear: wanted * METER, angular: spin }));
        self.theirs.set_speed(number(key), wanted, spin);
    }

    /// Lets both do what has to be done between two steps.
    fn prepare(&mut self) {
        self.ours.prepare();
        self.ours.remember_bounds();
        self.ours.finish();
        self.theirs.prepare();
        self.theirs.finish();
    }

    /// The islands that are about to wake.
    fn marked(&self) -> BTreeSet<IslandKey> {
        let bodies = self.bodies().into_iter().filter_map(|key| self.ours.details(key));
        let island = |body: &f4_physics::engine::body::Body| match body.activity {
            Activity::Resting(island) if self.ours.islands().is_marked(island) => Some(island),
            _ => None,
        };
        bodies.filter_map(island).collect()
    }

    /// Whether one of some bodies touches or misses another one by one cell of the grid, which decides what rests or wakes.
    ///
    /// A box can be off by one, as Havok's reciprocals are approximate and not the same on all processors.
    fn is_close_call(&self, keys: &[BodyKey]) -> bool {
        let gap = |one: Box16, other: Box16| {
            let gap = |low: [u16; 3], high: [u16; 3], axis: usize| i32::from(low[axis]) - i32::from(high[axis]);
            (0..3).map(|axis| gap(one.min, other.max, axis).max(gap(other.min, one.max, axis))).max().unwrap()
        };
        let all = self.bodies();
        keys.iter().any(|&key| {
            let Some(body) = self.ours.details(key) else { return false };
            all.iter().any(|&other| {
                let Some(known) = self.ours.details(other).filter(|known| known.is_added) else { return false };
                let matters = if body.motion.is_none() {
                    known.is_resting()
                } else {
                    known.motion.is_some() || self.ours.triggers().contains(&other)
                };
                other != key && matters && matches!(gap(body.bounds, known.bounds), -1..=2)
            })
        })
    }

    /// Whether there are islands that are connected.
    fn has_connected(&self) -> bool {
        let bodies = self.bodies().into_iter().filter_map(|key| self.ours.details(key));
        bodies.into_iter().any(|body| match body.activity {
            Activity::Resting(island) => self.ours.islands().first(island) != island,
            _ => false,
        })
    }

    /// Gives a random command for a body to both.
    fn command(&mut self, key: BodyKey, random: &mut Random) {
        let (body, pose) = (number(key), any_pose(random));
        let [velocity, spin] = [any_vector(random) * 5.0, any_vector(random) * 8.0];
        let point = self.ours.details(key).unwrap().place.position + any_vector(random);
        let kind = random.below(KINDS);
        /// How many kinds of commands there are.
        const KINDS: u32 = 32;
        let waking = [(Waking::Nobody, 0), (Waking::All, 1), (Waking::Changed, 2)][random.below(3) as usize];
        self.done.push(format!("command {kind} for {body}, {waking:?}"));
        let is_added = self.ours.details(key).unwrap().is_added;
        let can_move = self.ours.motion(key).is_some();
        let (ours, theirs) = (&mut self.ours, &mut self.theirs);
        let scaled = |velocity: Vec3| velocity * METER;
        // As hard as the body can take without turning like a drill.
        let hardness = ours.motion(key).map_or(1.0, |motion| {
            let inertia = motion.inverse_inertia.max_element().recip();
            if inertia.is_finite() { inertia.min(motion.inverse_mass.recip()) } else { 1.0 }
        });
        let [impulse, torque] = [velocity * hardness, spin * hardness];
        match kind {
            0 | 1 => {
                ours.put_quietly(key, pose, waking.0);
                theirs.put(body, pose, waking.1);
            }
            2 | 3 => {
                ours.change(key, Change::Velocity(Velocity { linear: scaled(velocity), angular: spin }));
                theirs.set_speed(body, velocity, spin);
            }
            4 => {
                ours.change(key, Change::Push { impulse: scaled(impulse), at: None });
                theirs.push(body, impulse);
            }
            5 => {
                ours.change(key, Change::Push { impulse: scaled(impulse), at: Some(point * METER) });
                theirs.push_at(body, impulse, point);
            }
            6 => {
                ours.change(key, Change::Turn(scaled(scaled(torque))));
                theirs.turn(body, torque);
            }
            // After half a turn, both ways are equally long.
            7 if ours.details(key).unwrap().place.pose().rotation.dot(pose.rotation).abs() > 1e-3 => {
                ours.change(key, Change::MoveTo { pose, seconds: 0.5 });
                if can_move {
                    theirs.move_to(body, pose, 0.5);
                }
            }
            8 => {
                let quality = [Quality::Moving, Quality::Thrown][random.below(2) as usize];
                ours.set_quality(key, quality);
                theirs.set_quality(body, (quality.priority() / 10) as u8);
            }
            9 => {
                let filter = Filter { layer: random.below(40) as u8, group: 0, ..Filter::default() };
                ours.change(key, Change::Filter(filter));
                theirs.set_filter(body, original::bits(filter));
            }
            // The original reads an island that is not there for bodies out of the world.
            10 if is_added => {
                let is_allowed = random.below(2) == 0;
                ours.allow_rest(key, is_allowed);
                theirs.allow_rest(body, is_allowed);
            }
            11 => {
                ours.change(key, Change::Wake);
                theirs.wake(body);
            }
            12 => {
                ours.set_velocity_at(key, scaled(velocity), point * METER);
                theirs.set_velocity_at(body, velocity, point);
                self.meet_speed(key, point, velocity, spin);
            }
            13 if can_move => {
                let pivot = [Pivot::Origin, Pivot::Center][random.below(2) as usize];
                self.ours.turn_to(key, pose.rotation, pivot, waking.0);
                self.theirs.turn_to(body, pose.rotation, pivot == Pivot::Center, waking.1);
            }
            14 => {
                let margin = random.below(3) as f32 * 0.1;
                self.done.push(format!("margin {margin}, {velocity}"));
                ours.look_ahead(key, margin * METER, scaled(velocity));
                theirs.look_ahead(body, margin, velocity);
            }
            15 => {
                ours.take_back(key, 0.25);
                theirs.take_back(body, 0.25);
            }
            _ => self.rearrange(kind, key, point, random),
        }
    }

    /// The commands that add, remove or weigh bodies, or concern more than one.
    fn rearrange(&mut self, kind: u32, key: BodyKey, point: Vec3, random: &mut Random) {
        let (body, can_move) = (number(key), self.ours.motion(key).is_some());
        match kind {
            16 => {
                let index = random.below(self.systems.len() as u32) as usize;
                self.done.push(format!("hide or show {:?}", self.systems[index].1.bodies()));
                let (system, other) = &self.systems[index];
                if self.ours.details(self.ours.bodies(*system)[0]).unwrap().is_added {
                    self.ours.hide(*system);
                    self.theirs.hide(other);
                } else {
                    self.ours.show(*system, Start::Awake);
                    self.theirs.show(other, false);
                }
            }
            17 => {
                self.prepare();
            }
            18 => {
                let index = random.below(self.systems.len() as u32) as usize;
                let (system, other) = self.systems.swap_remove(index);
                self.done.push(format!("remove {:?}", other.bodies()));
                self.ours.remove(system);
                self.theirs.remove(&other);
            }
            19 if can_move => {
                // Without a mass, only the game moves it.
                let weight = self.ours.details(key).unwrap().weight;
                let kilograms = if random.below(3) == 0 { 0.0 } else { 1.0 + random.below(50) as f32 };
                if weight.is_known() {
                    self.ours.change(key, Change::Mass(kilograms));
                    self.theirs.set_mass(body, kilograms);
                }
            }
            20 => self.change_mover(key, random),
            21 => self.attach(key, WEIGHINGS[random.below(2) as usize], random),
            // The test does not know how dense the game takes something to be that never moved, which then decides its mass.
            22 if can_move && !(self.remade.contains(&key) && self.ours.motion(key).unwrap().is_keyframed()) => {
                // Nothing can be taken away from what was not weighed yet.
                self.prepare();
                let weighing = WEIGHINGS[random.below(2) as usize];
                let other = self.ours.motion(key).unwrap().bodies.iter().copied().find(|other| *other != key);
                self.ours.detach(key, weighing);
                self.theirs.detach(body, original_weighing(weighing));
                if let Some(other) = other.filter(|_| random.below(2) == 0) {
                    // Nothing has looked for contacts between them yet, and now nothing has to.
                    self.done.push(format!("attach {} again", number(other)));
                    self.ours.attach(key, &[other], weighing);
                    self.theirs.attach(body, &[number(other)], original_weighing(weighing));
                }
            }
            23 if can_move => {
                self.ours.set_center(key, point * METER);
                self.theirs.set_center(body, point);
            }
            24 if can_move => {
                for seconds in [-0.02, 0.05] {
                    let (ours, theirs) =
                        (self.ours.predicted(key, seconds).unwrap(), self.theirs.predicted(body, seconds));
                    assert!((ours.position / METER).abs_diff_eq(theirs.translation, 2e-3), "{ours:?} and {theirs:?}");
                    let ours = Mat3::from_quat(ours.rotation);
                    assert!(ours.abs_diff_eq(theirs.rotation, 2e-3), "{ours:?} and {theirs:?}");
                }
            }
            25 => {
                let center = any_vector(random) * 400.0;
                self.ours.recenter(center * METER);
                self.theirs.recenter(center);
            }
            _ => self.change_a_part(kind, key, random),
        }
    }

    /// The commands that change one of the things that others change together, or what a step will use.
    fn change_a_part(&mut self, kind: u32, key: BodyKey, random: &mut Random) {
        let (body, can_move) = (number(key), self.ours.motion(key).is_some());
        let speed = self.ours.motion(key).map(f4_physics::engine::motion::Motion::speed).unwrap_or_default();
        let [velocity, spin] = [any_vector(random) * 5.0, any_vector(random) * 8.0];
        match kind {
            26 => {
                let rotation = self.ours.details(key).unwrap().place.pose().rotation;
                let position = any_pose(random).position;
                self.ours.put_quietly(key, Pose { position, rotation }, Waking::Changed);
                self.theirs.set_position(body, position / METER, 2);
            }
            27 => {
                self.ours.change(key, Change::Velocity(Velocity { linear: velocity * METER, angular: speed.angular }));
                self.theirs.set_velocity(body, velocity);
            }
            28 => {
                self.ours.change(key, Change::Velocity(Velocity { linear: speed.linear * METER, angular: spin }));
                self.theirs.set_spin(body, spin);
            }
            29 => {
                self.ours.change(key, Change::Scale(1.0));
                self.theirs.set_same_shape(body);
            }
            30 => {
                let others = self.bodies();
                let other = others[random.below(others.len() as u32) as usize];
                let material = self.theirs.body(number(other)).material;
                if material != self.theirs.body(body).material {
                    // No other command gives one this friction.
                    let friction = 2.0 + self.done.len() as f32;
                    self.ours.set_material(key, 0, Material { friction, ..Material::default() });
                    self.theirs.set_material(body, material);
                }
            }
            31 if can_move => {
                let known = [(1, Properties::MOVING), (2, Properties::KEYFRAMED), (3, Properties::FROZEN)];
                let (index, properties) = known[random.below(3) as usize];
                self.ours.set_properties(key, properties);
                self.theirs.set_properties(body, index);
            }
            _ => {}
        }
    }

    /// Lets something else move a body.
    fn change_mover(&mut self, key: BodyKey, random: &mut Random) {
        let mover = [Motion::Fixed, Motion::Keyframed, Motion::Dynamic][random.below(3) as usize];
        let body = number(key);
        let (now, weight) = (self.ours.body(key).unwrap().motion, self.ours.details(key).unwrap().weight);
        self.done.push(format!("{now:?} becomes {mover:?}"));
        match (now, mover) {
            (Motion::Keyframed | Motion::Dynamic, Motion::Fixed) => self.theirs.hold_still(body),
            (Motion::Dynamic, Motion::Keyframed) => self.theirs.set_mass(body, 0.0),
            (Motion::Keyframed, Motion::Dynamic) if weight.is_known() => self.theirs.set_mass(body, weight.kilograms),
            // The game knows a center for what never moved, and files do not say it.
            (Motion::Fixed, _) if !weight.is_known() => return,
            (Motion::Fixed, Motion::Keyframed) => self.theirs.let_move(body, 0.0),
            (Motion::Fixed, Motion::Dynamic) => self.theirs.let_move(body, weight.kilograms),
            _ => {}
        }
        if now == Motion::Fixed {
            self.remade.push(key);
        }
        self.ours.change(key, Change::Motion(mover));
    }

    /// Holds one or two bodies together with another one, if there are some that can be.
    fn attach(&mut self, target: BodyKey, weighing: Weighing, random: &mut Random) {
        let is_ready = |key: BodyKey| {
            let body = self.ours.details(key).unwrap();
            // How hard a stick is to turn around its length is less than the last digit of what the game keeps for its shape.
            let is_stick = body.weight.inertia.max_element() > body.weight.inertia.min_element() * 1000.0;
            // The game goes on taking a body for fixed that never moved.
            body.is_added && body.motion.is_some() && body.weight.is_known() && !is_stick
        };
        if !is_ready(target) {
            return;
        }
        // The game weighs all by the density of the target, and we by what files say. So both have to be the same.
        let is_alike = |key: BodyKey| (self.densities[&key] / self.densities[&target] - 1.0).abs() < 1e-3;
        let mut others = self.bodies();
        others.retain(|key| *key != target && is_ready(*key) && is_alike(*key));
        if others.is_empty() {
            return;
        }
        let first = random.below(others.len() as u32) as usize;
        let others: Vec<_> = others.into_iter().skip(first).take(1 + random.below(2) as usize).collect();
        let numbers: Vec<_> = others.iter().map(|key| number(*key)).collect();
        self.done.push(format!("attach {numbers:?}, {weighing:?}"));
        self.is_weighed = true;
        if self.remade.contains(&target) {
            self.remade.extend(&others);
        }
        self.ours.attach(target, &others, weighing);
        self.theirs.attach(number(target), &numbers, original_weighing(weighing));
    }
}

/// Whether all bodies of a sample are one solid piece each. Boxes around others are larger in the game than ours, so other
/// bodies rest beside them.
fn is_solid(sample: &Sample) -> bool {
    sample.ours.bodies.iter().all(|body| !matches!(*body.shape, Shape::Mesh(_) | Shape::Compound(_)))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn solid_bodies_are_the_same_after_each_command() {
    follow_commands(is_solid, &[Start::Awake, Start::Resting], 29);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_bodies_are_the_same_after_each_command() {
    follow_commands(|_| true, &[Start::Awake], 31);
}

/// Gives random commands to worlds with samples that are `wanted`, and compares all after each.
fn follow_commands(wanted: fn(&Sample) -> bool, starts: &[Start], every: usize) {
    let game = game();
    let [mut fixed, mut moving] = samples(&game, every);
    fixed.retain(wanted);
    moving.retain(wanted);
    println!("{} fixed, {} moving", fixed.len(), moving.len());
    // Other commands for those who want to try more.
    let seed = std::env::var("F4_SEED").map_or(1, |seed| seed.parse().expect("a number"));
    let mut random = Random::new(seed);
    let [mut commands, mut attached, mut close_calls] = [0; 3];
    for _ in 0..100 {
        let (mut both, mut last) = (Both::new(&game), None);
        for _ in 0..120 {
            let marked = both.marked();
            let (mut changed, mut is_close) = (Vec::new(), false);
            if both.systems.len() < 4 || random.below(12) == 0 {
                let samples = if random.below(4) == 0 { &fixed } else { &moving };
                let start = starts[random.below(starts.len() as u32) as usize];
                let sample = &samples[random.below(samples.len() as u32) as usize];
                // Two of the same can be put together.
                let sample = last.filter(|_| random.below(2) == 0).unwrap_or(sample);
                last = Some(sample);
                both.add(sample, any_pose(&mut random), start);
                if start == Start::Resting {
                    changed.extend(both.systems.last().iter().flat_map(|(system, _)| both.ours.bodies(*system)));
                }
            } else {
                let bodies = both.bodies();
                let key = bodies[random.below(bodies.len() as u32) as usize];
                if both.ours.motion(key).is_none() {
                    changed.push(key);
                    is_close = both.is_close_call(&changed);
                }
                both.command(key, &mut random);
                if random.below(8) == 0 && both.marked().difference(&marked).count() <= 1 {
                    both.done.push("prepare".into());
                    both.prepare();
                }
            }
            if is_close || both.is_close_call(&changed) {
                close_calls += 1;
                break;
            }
            both.compare();
            both.refresh();
            commands += 1;
            // The game wakes islands in the order in which its tree of boxes finds them. So nothing can be compared after
            // that if there are several.
            if both.marked().difference(&marked).count() > 1 || both.has_connected() {
                break;
            }
        }
        attached += both.done.iter().filter(|done| done.starts_with("attach")).count();
    }
    println!("{commands} commands, {attached} times bodies were put together, {close_calls} close calls");
    assert!(commands > 5000 && attached > 3, "there are too few commands");
}
