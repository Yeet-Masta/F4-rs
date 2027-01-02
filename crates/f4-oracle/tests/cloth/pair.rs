//! Our cloth and the game's on the same body.
//!
//! What the operators of a step do is not ours yet, so the game does it in our cloth, too, with a second cloth of its
//! own. Rounding is not the same everywhere, and cloth makes any difference larger with time. So ours gets the state of
//! the game's after each step, once the two were compared.

use std::{ptr, sync::Arc};

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_oracle::{
    game::Game,
    havok::{self, Collider, Particles},
    scenes::SceneObject,
};
use f4_physics::{
    Velocity,
    cloth::{Buffer, Cloth, Mode, MovingCollider, Operator, Vertices, VolumeFrame},
};
use f4_scene::cloth::{Body, Frame, Garment, Limits, Worn};
use glam::{Affine3A, Mat3, Mat4, Vec3};

use super::{Clothing, Dressed, STEP, any_rotation, any_vector};

/// Somebody who wears the cloth of the game and ours.
pub struct Pair<'a> {
    pub name: &'a str,
    pub game: Dressed<'a>,
    pub ours: Vec<Worn>,
    /// Each does what the operators of one of ours do.
    helpers: Vec<havok::Cloth<'a>>,
    /// The bones of the body, each with its place at first in the space of what it hangs on.
    bones: Vec<(SceneObject<'a>, Transform)>,
    place: Transform,
    /// The time since the last step.
    rest: f32,
    /// Whether ours goes on from the game's state in each step.
    pub keeps_together: bool,
}

/// How far both are apart at most, in units. Turns count as if something was 10 units away.
#[derive(Debug, Default)]
pub struct Apart {
    /// What only depends on bones: their places and that of the cloth's own ones.
    pub bones: Most,
    /// What the operators of a step did, which make differences larger. If a particle goes further than a unit in a part
    /// of a step, this is for each of them.
    pub cloth: Most,
}

/// What a cloth of the game has at some time.
#[derive(Clone, Debug)]
pub struct State {
    particles: Particles,
    colliders: Vec<Collider>,
    carrier: Transform,
    volumes: Vec<(usize, Transform, Mat3)>,
}

impl<'a> Pair<'a> {
    pub fn new(game: &'a Game, clothing: &'a Clothing, place: Transform) -> Self {
        Self::on(clothing.skeleton, game, clothing, place)
    }

    /// For somebody with any bones.
    pub fn on(skeleton: &[u8], game: &'a Game, clothing: &'a Clothing, place: Transform) -> Self {
        let dressed = clothing.wear_on(skeleton, game, &place);
        let helpers = clothing.wear_on(skeleton, game, &place).cloths;
        let garment = Garment::read(&clothing.cloth).unwrap();
        assert_eq!(garment.fabrics.len(), dressed.cloths.len(), "{}", clothing.path);
        let ours = garment.fabrics.iter().zip(&dressed.cloths).map(|(fabric, cloth)| {
            let bones = bones_of(cloth);
            Worn::new(Arc::clone(fabric), Arc::clone(&garment.skeleton), &Body { place, bones: &bones })
        });
        let ours = ours.collect();
        let own: Vec<_> = dressed.cloths.iter().flat_map(own_nodes).collect();
        let bones = dressed.body.all().into_iter().skip(1).filter(|bone| !own.contains(&bone.address()));
        let bones = bones.map(|bone| (bone, local(bone))).collect();
        let (name, game) = (&clothing.path[..], dressed);
        let mut pair = Self { name, game, helpers, ours, bones, place, rest: 0.0, keeps_together: true };
        pair.restart(&Limits::default());
        // The bones of the cloth are new in the scene.
        pair.game.body.update(None);
        pair
    }

    /// Lets both start anew, as when somebody was not seen for a while.
    pub fn restart(&mut self, limits: &Limits) {
        self.ours.iter_mut().for_each(Worn::restart);
        self.game.cloths.iter_mut().for_each(|cloth| cloth.restart(limits.can_follow));
        self.set_mode(Mode::Falling);
    }

    /// Says whether the cloth is to hang still when it is seen first.
    pub fn set_settles(&mut self, settles: bool) {
        self.ours.iter_mut().for_each(|cloth| cloth.settles = settles);
        self.game.cloths.iter_mut().for_each(|cloth| cloth.set_settles(settles));
    }

    /// Makes what the body has above bones of the cloth larger or smaller.
    pub fn scale(&mut self, random: &mut Random) {
        for (ours, theirs) in self.ours.iter_mut().zip(&mut self.game.cloths) {
            let bones = theirs.bones();
            let named = bones.nodes.iter().enumerate().zip(&bones.written).filter(|(_, is_own)| !**is_own);
            let named: Vec<_> =
                named.filter_map(|((bone, node), _)| Some((bone, node.as_ref()?.name.clone()))).collect();
            let sizes: Vec<_> = named.iter().map(|(bone, _)| (*bone, Vec3::ONE + any_vector(random) * 0.3)).collect();
            theirs.scale_bones(&sizes);
            ours.set_sizes(|name| {
                let found = named.iter().position(|(_, found)| Name::new(found) == name)?;
                Some(sizes[found].1)
            });
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.ours.iter_mut().for_each(|cloth| cloth.set_mode(mode));
        self.game.cloths.iter_mut().for_each(|cloth| cloth.set_goal(mode == Mode::Falling));
    }

    /// Moves the body, and turns each of its bones by up to some part of any turn. Those of the cloth go along.
    pub fn pose(&mut self, place: Transform, turn: f32, random: &mut Random) {
        self.place = place;
        self.game.body.place(&place);
        for (bone, local) in &self.bones {
            let whole = glam::Quat::from_mat3(&any_rotation(random));
            let turn = Mat3::from_quat(glam::Quat::IDENTITY.slerp(whole, turn));
            bone.place(&Transform { rotation: local.rotation * turn, ..*local });
        }
        self.game.body.update(None);
    }

    /// Takes both along to where a bone is.
    pub fn follow(&mut self, bone: &str) {
        let node = self.game.body.all().into_iter().find(|node| node.name().eq_ignore_ascii_case(bone));
        self.game.file.follow_bone(node.expect("a bone of the body"));
        for (ours, theirs) in self.ours.iter_mut().zip(&self.game.cloths) {
            ours.follow(&Body { place: self.place, bones: &bones_of(theirs) }, Name::new(bone));
        }
    }

    /// Lets a frame go by for both, and gives the most that they were apart.
    pub fn frame(&mut self, length: f32, slowdown: f32, limits: &Limits) -> Apart {
        // As in the game, there is always at least one step, and never more than six.
        let length = length.max(STEP - self.rest);
        let whole = self.rest + length;
        let steps = ((whole / STEP) as u32).min(6);
        let rest = [self.rest, whole - steps as f32 * STEP];
        self.rest = rest[1];
        let frame = Frame { rest, length, step: STEP, steps, slowdown };

        let mut apart = Apart::default();
        for (number, ours) in self.ours.iter_mut().enumerate() {
            let theirs = &mut self.game.cloths[number];
            theirs.set_slowdown(slowdown.max(1.0));
            theirs.recenter();
            theirs.begin_frame(rest, length, STEP, steps);
            let after: Vec<_> = (0..steps)
                .map(|_| {
                    theirs.solve(STEP * slowdown, (STEP, limits.steps_to_settle));
                    (State::of(theirs), theirs.bones())
                })
                .collect();

            let bones = bones_of(theirs);
            let body = Body { place: self.place, bones: &bones };
            let helper = &mut self.helpers[number];
            let mut steps = 0;
            ours.frame(&body, &frame, limits, |operator, cloth, bones, seconds| {
                help(helper, operator, cloth, bones, seconds);
                if !is_last(cloth, operator) {
                    return;
                }
                if self.keeps_together {
                    let (state, theirs) = &after[steps];
                    for (bone, matrix) in theirs.matrices.iter().enumerate() {
                        let matrix = Affine3A::from_mat4(*matrix);
                        if theirs.written[bone] {
                            bones[bone] = matrix;
                        } else {
                            apart.bones.add(places_apart(&bones[bone], &matrix));
                        }
                    }
                    // Jumps can throw particles thousands of units away, where nothing is exact.
                    let way = furthest(&state.particles.positions, &state.particles.previous);
                    // They can even tear cloth to pieces. Then both have to be torn.
                    if !(state.is_torn() && !cloth.is_finite()) {
                        apart.cloth.add(state.apart(cloth) / way.max(1.0));
                    }
                    state.give(cloth);
                }
                steps += 1;
            });
            if !self.keeps_together {
                apart.cloth.add(State::of(theirs).apart(ours.cloth()));
                continue;
            }
            assert_eq!(steps, after.len(), "the steps of {}", self.name);
            assert_eq!(theirs.stiffness(), (2, [ours.cloth().slowdown, 1.0]), "how slow time is for {}", self.name);
        }
        apart.bones.add(self.bones_apart());
        apart
    }

    /// How far the bones are apart that the cloths move.
    pub fn bones_apart(&self) -> f32 {
        let mut most = Most::default();
        for (ours, theirs) in self.ours.iter().zip(&self.game.cloths) {
            let bones = theirs.bones();
            let mut count = 0;
            for (bone, place) in ours.moved_bones() {
                let node = bones.nodes[bone].as_ref().expect("the game makes these bones");
                most.add(places_apart(&matrix(&place), &matrix(&node.world)));
                count += 1;
            }
            assert_eq!(count, bones.written.iter().filter(|written| **written).count(), "bones of {}", self.name);
            let follows = bones.states[0] == Some(theirs.state());
            assert_eq!(follows, ours.cloth().mode() == Mode::Following, "what {} does", self.name);
        }
        most.0
    }

    /// How far all else is apart.
    pub fn cloth_apart(&self) -> f32 {
        let mut most = Most::default();
        let pairs = self.ours.iter().zip(&self.game.cloths);
        pairs.for_each(|(ours, theirs)| most.add(State::of(theirs).apart(ours.cloth())));
        most.0
    }
}

/// The most of some numbers.
#[derive(Debug, Default)]
pub struct Most(pub f32);

impl Most {
    /// Not a number is more than everything.
    pub fn add(&mut self, number: f32) {
        if number > self.0 || number.is_nan() {
            self.0 = number;
        }
    }
}

impl State {
    pub fn of(cloth: &havok::Cloth) -> Self {
        Self {
            particles: cloth.particles(),
            colliders: cloth.colliders(),
            carrier: cloth.carrier(),
            volumes: cloth.volume_frames(),
        }
    }

    /// Whether some of its particles are nowhere.
    fn is_torn(&self) -> bool {
        let Particles { positions, previous, normals } = &self.particles;
        [positions, previous, normals].into_iter().flatten().any(|vector| !vector.is_finite())
    }

    /// The most that it differs from ours, in units. Turns count as if something was 10 units away, and speeds as the way
    /// of a step.
    pub fn apart(&self, ours: &Cloth) -> f32 {
        let mut most = Most::default();
        most.add(furthest(&self.particles.positions, &ours.particles.positions));
        most.add(furthest(&self.particles.previous, &ours.previous));
        most.add(furthest(&self.particles.normals, &ours.particles.normals));
        assert_eq!(self.colliders.len(), ours.colliders.len(), "as many colliders");
        for (theirs, ours) in self.colliders.iter().zip(&ours.colliders) {
            most.add(places_apart(&matrix(&theirs.place), &ours.place));
            most.add((theirs.velocity - ours.velocity.linear).length() * STEP);
            most.add((theirs.spin - ours.velocity.angular).length() * STEP * 10.0);
        }
        if ours.fabric().carrier.is_some() {
            most.add(places_apart(&matrix(&self.carrier), &ours.carried_from));
        }
        for (rule, place, turn) in &self.volumes {
            most.add(places_apart(&matrix(place), &ours.frames[*rule].place));
            most.add(places_apart(&Affine3A::from_mat3(*turn), &Affine3A::from_mat3(ours.frames[*rule].turn.into())));
        }
        most.0
    }

    /// Puts it into a cloth of ours.
    fn give(&self, ours: &mut Cloth) {
        let Particles { positions, previous, normals } = self.particles.clone();
        ours.particles = Vertices { positions, normals };
        ours.previous = previous;
        for (ours, theirs) in ours.colliders.iter_mut().zip(&self.colliders) {
            *ours = MovingCollider {
                place: matrix(&theirs.place),
                velocity: Velocity { linear: theirs.velocity, angular: theirs.spin },
            };
        }
        ours.carried_from = matrix(&self.carrier);
        for (rule, place, turn) in &self.volumes {
            ours.frames[*rule] = VolumeFrame { place: matrix(place), turn: (*turn).into() };
        }
    }
}

/// Whether an operator is the last one of a step.
fn is_last(cloth: &Cloth, operator: &Operator) -> bool {
    let fabric = cloth.fabric();
    let order = match (cloth.mode(), &fabric.following) {
        (Mode::Following, Some(following)) => following,
        _ => &fabric.falling,
    };
    order.last().is_some_and(|&last| ptr::eq(&raw const fabric.operators[last], operator))
}

/// Lets the game do what an operator of ours does.
fn help(helper: &mut havok::Cloth, operator: &Operator, cloth: &mut Cloth, bones: &mut [Affine3A], seconds: f32) {
    let number = cloth.fabric().operators.iter().position(|found| ptr::eq(found, operator)).unwrap();
    let [following, falling] = helper.bones().states;
    let state = if cloth.mode() == Mode::Following { following } else { falling };
    helper.set_state(state.unwrap_or(0));
    // This looks how long the parts of a step are, on which damping depends.
    helper.set_slowdown(cloth.slowdown);
    helper.begin_step(seconds);

    let Vertices { positions, normals } = cloth.particles.clone();
    helper.set_particles(&Particles { positions, normals, previous: cloth.previous.clone() });
    let colliders = cloth.colliders.iter().map(|collider| Collider {
        place: transform(&collider.place),
        velocity: collider.velocity.linear,
        spin: collider.velocity.angular,
    });
    helper.set_colliders(&colliders.collect::<Vec<_>>());
    helper.set_carrier(&transform(&cloth.carried_from));
    let frames = helper.volume_frames().into_iter().map(|(rule, ..)| {
        let VolumeFrame { place, turn } = cloth.frames[rule];
        (rule, transform(&place), turn.into())
    });
    helper.set_volume_frames(&frames.collect::<Vec<_>>());
    let scratch: Vec<_> = helper.scratch_buffers().into_iter().enumerate().collect();
    for &(number, buffer) in &scratch {
        let Vertices { positions, normals } = cloth.vertices(Buffer::Scratch(number)).clone();
        helper.set_vertices(buffer, &havok::Vertices { positions, normals });
    }
    for (bone, matrix) in bones.iter().enumerate() {
        helper.set_matrix(bone, Mat4::from(*matrix));
    }

    helper.run(number, seconds);

    State::of(helper).give(cloth);
    for (number, buffer) in scratch {
        let havok::Vertices { positions, normals } = helper.vertices(buffer);
        *cloth.vertices_mut(Buffer::Scratch(number)) = Vertices { positions, normals };
    }
    for (bone, matrix) in bones.iter_mut().zip(helper.bones().matrices) {
        *bone = Affine3A::from_mat4(matrix);
    }
    helper.end_step(seconds);
}

/// Where the body has the bones that a cloth knows, without those that the cloth moves.
pub fn bones_of(cloth: &havok::Cloth) -> Vec<Option<Transform>> {
    let bones = cloth.bones();
    let nodes = bones.nodes.into_iter().zip(bones.written);
    nodes.map(|(node, is_own)| node.filter(|_| !is_own).map(|node| node.world)).collect()
}

/// The addresses of the bones that a cloth moves, and of what the game puts above those without a parent.
fn own_nodes(cloth: &havok::Cloth) -> Vec<usize> {
    let bones = cloth.bones();
    let known: Vec<_> = bones.nodes.iter().flatten().map(|node| node.address).collect();
    let own = bones.nodes.into_iter().zip(bones.written).filter(|(_, is_own)| *is_own);
    let own = own.filter_map(|(node, _)| node).map(|node| (node.address, node.parent));
    own.flat_map(|(own, parent)| [Some(own), Some(parent).filter(|parent| !known.contains(parent))]).flatten().collect()
}

/// The place of a bone in the space of what it hangs on.
fn local(bone: SceneObject) -> Transform {
    // SAFETY: everything in a scene has its place here: three axes, then where it is and its size.
    let [x, y, z, place] = unsafe { bone.get::<[[f32; 4]; 4]>(0x30) }.map(glam::Vec4::from);
    let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
    Transform { rotation, translation: place.truncate(), scale: place.w }
}

fn transform(place: &Affine3A) -> Transform {
    Transform { rotation: place.matrix3.into(), translation: place.translation.into(), scale: 1.0 }
}

pub fn matrix(place: &Transform) -> Affine3A {
    Affine3A::from_mat3_translation(place.rotation, place.translation)
}

/// How far two places are apart at most, with turns as if something was 10 units away.
pub fn places_apart(one: &Affine3A, other: &Affine3A) -> f32 {
    let mut most = Most::default();
    most.add(one.translation.distance(other.translation));
    (one.matrix3 - other.matrix3).to_cols_array().into_iter().for_each(|part| most.add(part.abs() * 10.0));
    most.0
}

/// How far two places for the same point are apart at most.
pub fn furthest(one: &[Vec3], other: &[Vec3]) -> f32 {
    assert_eq!(one.len(), other.len(), "as many points");
    let mut most = Most::default();
    one.iter().zip(other).for_each(|(one, other)| most.add(one.distance(*other)));
    most.0
}
