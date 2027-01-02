//! Somebody with a ragdoll, in a world of the game and in one of ours.

use std::{collections::HashMap, ffi::c_void, sync::Arc};

use f4_animation::{
    Placement, Pose, Ragdoll,
    graph::{Follow, PlaceMode, Power, Project, RagdollControls, Shares},
    ragdoll::{Driver, Orders, Scene, Taken},
};
use f4_core::{maths::Transform, name::Name};
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    game::Game,
    havok::{self, Bone, Character, Controls, Track},
    shading::Memory,
};
use f4_physics::{
    BodyKey, Change, Engine, Layers, METER, Physics, Pose as Place,
    body::Motor,
    engine::{
        Space,
        drive::{self, Following, Pulled},
    },
};
use f4_scene::collision;
use glam::{Quat, Vec3};

use crate::{
    files::Found,
    original::Collision,
    twins::{self, SECONDS, Twins},
};

/// How many numbers a torque has in units of the game for each in meters.
const TORQUE: f32 = METER * METER;

/// Somebody in both worlds.
pub struct Person<'a> {
    pub path: &'static str,
    // These refer to what comes after them, so they go first.
    pub character: Character<'a>,
    pub game_ragdoll: havok::Ragdoll,
    pub twins: Twins<'a>,
    pub project: Project,
    pub ragdoll: Arc<Ragdoll>,
    pub driver: Driver,
}

/// What both say after a step: the pose of the actor, and where it is.
pub type Both = [(Vec<Placement>, Placement); 2];

fn first<'a>(file: &'a Packfile, class: &str) -> Option<Object<'a>> {
    file.objects().find(|object| object.class_name() == class)
}

fn text(object: Object, member: &str) -> String {
    match object.get(member) {
        Some(Value::Text(Some(text))) => text.to_string(),
        _ => String::new(),
    }
}

/// The project in the folder of a creature whose skeleton lies beside a mesh, by its path below `Meshes`.
pub fn project_of(game: &mut Game, found: &Found) -> Option<String> {
    let behaviors = game.behaviors();
    let (folder, mesh) = found.path.split_once(r"\characterassets\")?;
    // Others stand for the same bones, or have a file beside them for another thing.
    if mesh != "skeleton.nif" {
        return None;
    }
    let projects = behaviors.files().into_iter().filter(|path| {
        path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('\\')).is_some_and(|name| !name.contains('\\'))
    });
    let mut projects = projects.filter(|path| {
        let data = behaviors.file(path).unwrap();
        let Ok(file) = Packfile::read(&data) else { return false };
        let Some(strings) = first(&file, "hkbProjectStringData") else { return false };
        let Some(Value::Text(Some(character))) = strings.get("characterFilenames").unwrap().as_list().unwrap().get(0)
        else {
            return false;
        };
        let Some(data) = behaviors.file(&format!(r"{folder}\{character}")) else { return false };
        let file = Packfile::read(&data).unwrap();
        first(&file, "hkbCharacterStringData").is_some_and(|strings| !text(strings, "ragdollName").is_empty())
    });
    let first = projects.next()?;
    Some(first.strip_prefix(r"meshes\")?.to_owned())
}

/// The body of each bone of the actor that has one, by its name in the mesh.
pub fn body_of(found: &Found, bone: Name) -> Option<usize> {
    found.bodies.iter().find(|(name, _)| *name == bone).map(|(_, body)| *body)
}

pub fn placement(bone: &Bone) -> Placement {
    Placement { translation: bone.translation, rotation: bone.rotation, scale: bone.scale }
}

pub fn bone(place: &Placement) -> Bone {
    let Placement { translation, rotation, scale } = *place;
    Bone { name: String::new(), translation, rotation, scale }
}

impl<'a> Person<'a> {
    /// Loads somebody into both worlds. `game` is used for nothing else meanwhile.
    pub fn load(game: &'a mut Game, found: &'static Found) -> Option<Self> {
        Self::load_in(game, found, 1.0)
    }

    /// The same for somebody of another size.
    pub fn load_in(game: &'a mut Game, found: &'static Found, size: f32) -> Option<Self> {
        type Scale = unsafe extern "win64" fn(*mut Memory, *const c_void, f32);

        let path = project_of(game, found)?;
        game.stand_in_for_ragdolls();
        let behaviors = game.behaviors();
        let mut read = |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
        let project = Project::load(&path, &mut read).unwrap();
        let data = Packfile::read(&found.data).unwrap();
        let ragdoll = Arc::new(project.ragdoll(&data, &|bone| body_of(found, bone)).unwrap()?);
        let mut character = behaviors.character(&path)?;
        let game: &'a Game = behaviors.game();

        let collision = Collision::load(game, &found.data);
        let mut theirs = twins::world(game, false);
        if size != 1.0 {
            // The list of what was scaled, which is all that this needs, is empty.
            let interface = Box::leak(Memory::new());
            // SAFETY: the signature of `hkbnpRagdollInterface::scalePhysicsData`, for data that nothing uses yet.
            unsafe { game.function::<Scale>(0x1_4173_74f0)(interface, collision.address(), size) };
        }
        let numbers: Vec<_> = (0..ragdoll.skeleton().bones().len()).map(|bone| ragdoll.bone(bone)).collect();
        // SAFETY: both stay as long as the process or the person, and the data was just loaded.
        let game_ragdoll = unsafe {
            character.renumber_ragdoll(collision.address(), &numbers);
            character.give_ragdoll((&raw mut *theirs.memory).cast(), collision.address())
        };
        character.show_ragdoll(&game_ragdoll);

        let mut system = collision::system(&found.data).unwrap();
        // Only the world of the original game listens to what breaks, and this one has none.
        system
            .joints
            .iter_mut()
            .filter_map(|joint| joint.strength.as_mut())
            .for_each(|strength| *strength = f32::INFINITY);
        system.bodies.iter_mut().for_each(|body| body.filter.is_off = true);
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        let mut ours = Engine::with_one_cell(layers, Space { size: 2000.0 * METER, ..Space::EXTERIOR });
        let system = ours.add(&system, &Transform { scale: size, ..Transform::IDENTITY });
        let twins = Twins { ours, theirs, system };
        Some(Self { path: &found.path, twins, character, game_ragdoll, project, ragdoll, driver: Driver::default() })
    }

    /// Lets both say the same about the ragdoll.
    pub fn say(&mut self, controls: &RagdollControls) {
        let off = Controls { part: 0.0, numbers: Vec::new(), bones: Vec::new() };
        let real = |number: Option<f32>| {
            number.map_or(off.clone(), |number| Controls { part: 1.0, numbers: vec![number], bones: Vec::new() })
        };
        let power = |power: Power| {
            let Power { torque, stiffness, damping, speed_by_distance, least_speed } = power;
            vec![torque, stiffness, damping, speed_by_distance, least_speed, 0.0, 0.0, 0.0]
        };
        let follow = |follow: Follow| {
            let Follow { by_parent, damping, acceleration, velocity, position, snap, .. } = follow;
            let ([speed, spin], [snap_speed, snap_spin]) = (follow.position_speed, follow.snap_speed);
            let [way, turn] = follow.snap_distance;
            let first = [by_parent, damping, acceleration, velocity, position, speed, spin, snap];
            [&first[..], &[snap_speed, snap_spin, way, turn], &[0.0; 4]].concat()
        };
        let place = match controls.place {
            None => off.clone(),
            Some(mode) => {
                let (mode, marks) = match mode {
                    PlaceMode::Kept => (0, [-1; 3]),
                    PlaceMode::Matched(marks) => (2, marks.map_or([-1; 3], |marks| marks.map(|mark| mark as i16))),
                    PlaceMode::Root => (4, [-1; 3]),
                };
                let [[a, b], [c, d], [e, f]] = marks.map(i16::to_le_bytes);
                let numbers = [[a, b, c, d], [e, f, mode, 0]].map(f32::from_le_bytes);
                Controls { part: 1.0, numbers: numbers.to_vec(), bones: Vec::new() }
            }
        };
        let held = controls.held.as_ref().map_or(off.clone(), |(part, weights)| Controls {
            part: *part,
            numbers: weights.clone(),
            bones: Vec::new(),
        });
        let character = &mut self.character;
        character.set_controls(Track::Powered, &palette(controls.powered.as_ref(), power));
        character.set_controls(Track::Followed, &palette(controls.followed.as_ref(), follow));
        character.set_controls(Track::Begin, &real(controls.begin));
        character.set_controls(Track::Blend, &real(controls.animation));
        character.set_controls(Track::Place, &place);
        character.set_controls(Track::Held, &held);
        character.set_controls(Track::Put, &off);
    }

    /// Lets both drive their bodies.
    pub fn drive(&mut self, controls: &RagdollControls, pose: &Pose, place: Placement) -> Option<Orders> {
        self.say(controls);
        let bones: Vec<_> = pose.bones.iter().map(bone).collect();
        self.character.set_pose(&bones);
        self.drive_played(controls, pose, place)
    }

    /// The same, where the game has played the pose and the controls itself.
    pub fn drive_played(&mut self, controls: &RagdollControls, pose: &Pose, place: Placement) -> Option<Orders> {
        self.character.drive(&self.game_ragdoll, &bone(&place), SECONDS);
        let scene = Scene { ragdoll: &self.ragdoll, controls, pose, place };
        let orders = self.driver.drive(&scene, SECONDS);
        match &orders {
            Some(orders) => obey(&mut self.twins, &self.ragdoll, orders, SECONDS),
            None => self.twins.ours.pull(self.twins.system, &vec![None; pose.bones.len()]),
        }
        orders
    }

    /// Gives what both take over from their bodies. Ours has nothing if the actor does not follow them.
    pub fn take_over(&mut self, controls: &RagdollControls, pose: &Pose, place: Placement) -> Both {
        let (theirs, there) = self.character.take_over(&self.game_ragdoll, &bone(&place));
        let bodies = self.bodies();
        let scene = Scene { ragdoll: &self.ragdoll, controls, pose, place };
        let taken = self.driver.take_over(&scene, &bodies, &|_| false);
        let Taken { pose, place: new } = taken.unwrap_or_else(|| Taken { pose: pose.clone(), place: None });
        [(pose.bones, new.unwrap_or(place)), (theirs.iter().map(placement).collect(), placement(&there))]
    }

    /// Where the bones of our ragdoll are in the world.
    pub fn bodies(&self) -> Pose {
        let Twins { ours, system, .. } = &self.twins;
        let count = self.ragdoll.skeleton().bones().len();
        let bones = ours.bodies(*system)[..count].iter().map(|body| {
            let Place { position, rotation } = ours.body(*body).unwrap().pose;
            Placement { translation: position, rotation, scale: Vec3::ONE }
        });
        Pose { bones: bones.collect() }
    }

    /// How far apart the speeds of the bodies of both are, in meters and radians a second.
    pub fn apart(&self) -> f32 {
        let twins = &self.twins;
        let apart = twins.bodies().into_iter().map(|body| {
            let [ours, theirs] = twins.states(body);
            let [our_axes, their_axes] = self.axes(body);
            (ours.velocity.distance(theirs.velocity)).max((our_axes * ours.spin).distance(their_axes * theirs.spin))
        });
        apart.fold(0.0, f32::max)
    }

    /// How the axes of a body are turned in both, which its spin is for.
    fn axes(&self, body: BodyKey) -> [Quat; 2] {
        let Twins { ours, theirs, .. } = &self.twins;
        [ours.motion(body).unwrap().axes, theirs.motion(theirs.body(twins::number(body)).motion).axes.rotation()]
    }

    /// How the axes of ours are turned, seen from those of the game, wherever the body itself is turned in both.
    fn between_axes(&self, body: BodyKey) -> Quat {
        let Twins { ours, theirs, .. } = &self.twins;
        let turned = theirs.body(twins::number(body)).place.transform().rotation;
        let turned = [ours.body(body).unwrap().pose.rotation, Quat::from_mat3(&turned)];
        let [our, their] = [0, 1].map(|index| turned[index].conjugate() * self.axes(body)[index]);
        their.conjugate() * our
    }

    /// Takes all bodies of ours to where they are in theirs, so that the next step begins from the same state.
    ///
    /// Axes of something as hard to turn around one as around another can be others in both, after it was let go of.
    /// They stay what they are.
    pub fn follow(&mut self) {
        let bodies = self.twins.bodies();
        let between: Vec<_> = bodies.iter().map(|body| self.between_axes(*body)).collect();
        self.twins.follow();
        let between = bodies.iter().map(|&body| twins::number(body)).zip(between).collect::<HashMap<_, _>>();
        self.twins.ours.go(|motion| {
            let between = between[&twins::number(motion.bodies[0])];
            if 1.0 - between.w.abs() > 1e-4 {
                motion.axes *= between;
                motion.spin = between.conjugate() * motion.spin;
                motion.last_spin = between.conjugate() * motion.last_spin;
            }
        });
    }

    /// Puts all bodies of both to where a pose of the actor has them.
    pub fn put(&mut self, pose: &Pose, place: Placement) {
        let there = self.in_world(pose, place);
        self.put_bones(&there);
    }

    /// Where the bones of the ragdoll are in the world for a pose of the actor.
    pub fn in_world(&self, pose: &Pose, place: Placement) -> Pose {
        let mut model = self.ragdoll.model_from_actor(pose);
        for bone in &mut model.bones {
            bone.translation *= place.scale.x;
            *bone = place * *bone;
        }
        model
    }

    /// Puts all bodies of both somewhere in the world.
    pub fn put_bones(&mut self, pose: &Pose) {
        let Twins { ours, theirs, system } = &mut self.twins;
        for (body, place) in ours.bodies(*system).to_vec().into_iter().zip(&pose.bones) {
            let place = Place { position: place.translation, rotation: place.rotation };
            ours.change(body, Change::Pose(place));
            theirs.put(twins::number(body), place, 1);
        }
    }
}

/// What each bone does, as a list of different things and the number of one for each bone.
fn palette<T: Copy + PartialEq>(shares: Option<&Shares<T>>, numbers: impl Fn(T) -> Vec<f32>) -> Controls {
    let Some(shares) = shares else { return Controls { part: 0.0, numbers: Vec::new(), bones: Vec::new() } };
    let mut items: Vec<T> = Vec::new();
    let bones = shares.bones.iter().map(|item| {
        let Some(item) = item else { return -1 };
        let known = items.iter().position(|known| known == item);
        known.unwrap_or_else(|| {
            items.push(*item);
            items.len() - 1
        }) as i8
    });
    let bones = bones.collect();
    Controls { part: shares.part, numbers: items.into_iter().flat_map(numbers).collect(), bones }
}

/// Lets the bodies of a ragdoll do what its driver says. The game will do this where it puts physics and animation
/// together.
fn obey(twins: &mut Twins, ragdoll: &Ragdoll, orders: &Orders, seconds: f32) {
    let Twins { ours, system, .. } = twins;
    let bodies = ours.bodies(*system).to_vec();
    let place = |place: &Placement| Place { position: place.translation, rotation: place.rotation };
    for (body, is_held) in bodies.iter().zip(&orders.held) {
        ours.hold(*body, *is_held);
    }
    if let Some(followed) = &orders.followed {
        let most = |[linear, angular]: [f32; 2]| drive::Most { linear: linear * METER, angular };
        let follow = |(follow, weight): (Follow, f32)| {
            let follow = drive::Follow {
                by_parent: follow.by_parent,
                damping: follow.damping,
                acceleration: follow.acceleration,
                velocity: follow.velocity,
                position: follow.position,
                position_speed: most(follow.position_speed),
                snap: follow.snap,
                snap_speed: most(follow.snap_speed),
                snap_distance: most(follow.snap_distance),
            };
            (follow, weight)
        };
        ours.follow(
            *system,
            &Following {
                pose: &orders.pose.bones.iter().map(place).collect::<Vec<_>>(),
                parents: &ragdoll.parents().collect::<Vec<_>>(),
                place: place(&orders.place),
                bodies: &followed.bones.iter().map(|bone| bone.map(follow)).collect::<Vec<_>>(),
                seconds,
                is_new: followed.is_new,
            },
        );
    }
    let pulled = orders.pulled.iter().zip(&orders.pose.bones).map(|(power, bone)| {
        power.map(|power| Pulled {
            rotation: bone.rotation,
            motor: Motor {
                torque: (-power.torque * TORQUE, power.torque * TORQUE),
                stiffness: power.stiffness,
                damping: power.damping,
                speed_by_distance: power.speed_by_distance,
                least_speed: power.least_speed,
            },
        })
    });
    ours.pull(*system, &pulled.collect::<Vec<_>>());
    for (bone, there) in &orders.moved {
        ours.change(bodies[*bone], Change::MoveTo { pose: place(there), seconds });
    }
}
