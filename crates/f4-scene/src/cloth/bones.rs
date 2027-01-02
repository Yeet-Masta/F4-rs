//! The bones between somebody and their cloth.

use f4_animation::skeleton::Bone;
use f4_core::{maths::Transform, name::Name};
use f4_physics::{
    METER, Pose,
    cloth::{Cloth, Fabric, matrix},
};
use glam::{Affine3A, Mat3, Quat, Vec3};

use super::{Body, Frame, Limits};

/// What a cloth knows about the bones of its skeleton.
///
/// Some are bones of a body, which animations move. The others are its own: it hangs them on those of the body and moves
/// them itself.
///
/// To the operators of the cloth, bones are matrices near the [origin](Self::origin), where numbers are precise.
#[derive(Clone, Debug)]
pub struct Bones {
    /// The name of each bone, and which one it hangs on.
    known: Vec<(Name, Option<usize>)>,
    /// For each bone, whether its place is taken from the body: operators ask for it, or a bone of the cloth hangs on it.
    needs: Vec<bool>,
    /// The topmost bone that the body has.
    root: Option<usize>,
    /// Where each bone is in the space of that one, if nothing moves them.
    from_root: Vec<Pose>,
    /// The bones of the cloth and those that they hang on, parents first.
    chain: Vec<ChainBone>,
    /// Where the cloth has all bones.
    pub matrices: Vec<Affine3A>,
    /// Where the body has the bones at the end of this frame.
    targets: Vec<Pose>,
    /// Where the cloth had them at the end of the last one.
    last: Vec<Pose>,
    /// Where the topmost bone was in the last frame.
    previous_root: Pose,
    /// The middle of the space in which the cloth falls.
    origin: Vec3,
    /// How this frame is cut into steps, and how many of them were begun.
    frame: Frame,
    steps: u32,
    /// Whether no frame was finished yet since the start.
    is_first_frame: bool,
    /// Whether no step was.
    is_first_step: bool,
}

/// A bone of the cloth, or one that such a bone hangs on.
#[derive(Clone, Copy, Debug)]
struct ChainBone {
    bone: usize,
    /// Where the cloth had it after the last step.
    before: Pose,
    /// Where it is at the end of the frame.
    now: Pose,
    /// How much it stretches what hangs on it.
    size: Option<Vec3>,
    /// What only bones of the cloth have.
    own: Option<OwnBone>,
}

/// A bone that the cloth moves.
#[derive(Clone, Copy, Debug)]
struct OwnBone {
    /// The place in the chain of the bone that it hangs on. Without one it hangs on the [whole](whole) body.
    parent: Option<usize>,
    /// Its place in the space of that.
    local: Transform,
    /// Its place in the world.
    world: Transform,
}

impl Bones {
    /// Hangs the bones of a cloth on a body.
    pub fn new(skeleton: &[Bone], fabric: &Fabric, body: &Body) -> Self {
        let count = skeleton.len();
        let rest = skeleton.iter().map(|bone| Pose { position: bone.rest.translation, rotation: bone.rest.rotation });
        let rest: Vec<_> = rest.collect();
        let mut in_model: Vec<Pose> = Vec::with_capacity(count);
        for (bone, rest) in skeleton.iter().zip(&rest) {
            in_model.push(bone.parent.map_or(*rest, |parent| after(&in_model[parent], rest)));
        }
        let depth = |bone: usize| std::iter::successors(Some(bone), |&bone| skeleton[bone].parent).count();
        let found = (0..count).filter(|&bone| body.bone(bone).is_some());
        let root = found.min_by_key(|&bone| depth(bone));
        let from_root = match root {
            Some(root) => in_model.iter().map(|bone| between(&in_model[root], bone)).collect(),
            None => vec![REST; count],
        };
        let chain = chain(skeleton, fabric, body, &rest, &in_model);
        let mut needs = fabric.needs.clone();
        for above in chain.iter().filter(|chained| chained.own.is_none()) {
            needs[above.bone] = true;
        }
        let mut bones = Self {
            chain,
            needs,
            known: skeleton.iter().map(|bone| (bone.name, bone.parent)).collect(),
            root,
            from_root,
            matrices: vec![Affine3A::IDENTITY; count],
            targets: vec![REST; count],
            last: vec![REST; count],
            previous_root: pose(&body.place),
            origin: Vec3::ZERO,
            frame: Frame::default(),
            steps: 0,
            is_first_frame: true,
            is_first_step: true,
        };
        bones.hang(body);
        bones
    }

    /// The bones that the cloth moves, each with its place in the world.
    pub fn moved(&self) -> impl Iterator<Item = (usize, Transform)> {
        self.chain.iter().filter_map(|chained| Some((chained.bone, chained.own?.world)))
    }

    /// Whether nothing was done yet since the start.
    pub fn is_new(&self) -> bool {
        self.is_first_frame && self.is_first_step
    }

    /// Makes the next frame the first one.
    pub fn forget(&mut self) {
        self.is_first_frame = true;
        self.is_first_step = true;
    }

    /// Says how large bones of the body are, by name. Cloth is stretched with what it hangs on.
    pub fn set_sizes(&mut self, size: impl Fn(Name) -> Option<Vec3>) {
        for chained in self.chain.iter_mut().filter(|chained| chained.own.is_none()) {
            chained.size = size(self.known[chained.bone].0);
        }
    }

    /// Lets the cloth's own bones follow the body as they hang now, without any time for the cloth.
    pub fn hang(&mut self, body: &Body) {
        for index in 0..self.chain.len() {
            let Some(own) = self.chain[index].own else { continue };
            let world = self.parent_in_world(own, body) * own.local;
            self.chain[index].own = Some(OwnBone { world, ..own });
        }
    }

    /// Where what a bone of the cloth hangs on is in the world.
    fn parent_in_world(&self, own: OwnBone, body: &Body) -> Transform {
        let Some(parent) = own.parent else { return whole(body) };
        let ChainBone { bone, own, .. } = self.chain[parent];
        own.map(|own| own.world).or_else(|| body.bone(bone)).unwrap_or_else(|| whole(body))
    }

    /// Where a bone is in the world, if it is anywhere.
    fn in_world(&self, bone: usize, body: &Body) -> Option<Transform> {
        let own = self.moved().find_map(|(moved, world)| (moved == bone).then_some(world));
        own.or_else(|| body.bone(bone))
    }

    /// Starts a frame.
    pub fn begin_frame(&mut self, frame: Frame) {
        self.frame = frame;
        self.steps = 0;
    }

    /// Moves the middle of the space in which the cloth falls to the body, once that is too far away from it. The world
    /// is so large that numbers far from its middle are too coarse for cloth.
    pub fn recenter(&mut self, cloth: &mut Cloth, body: &Body) {
        /// What is too far, in units. That is a bit more than seven cells.
        const FAR: f32 = 30_000.0;
        let root = self.root.and_then(|root| self.in_world(root, body)).unwrap_or_default().translation;
        let way = root - self.origin;
        if way.length_squared() > FAR * FAR {
            self.teleport(cloth, &Pose { position: -way, rotation: Quat::IDENTITY });
            self.origin = root;
        }
    }

    /// Takes the cloth and what is known about the bones to another place.
    fn teleport(&mut self, cloth: &mut Cloth, way: &Pose) {
        cloth.teleport(way);
        for last in &mut self.last {
            *last = after(way, last);
        }
        for chained in &mut self.chain {
            chained.before = after(way, &chained.before);
        }
        if let Some(carrier) = cloth.fabric().carrier {
            self.matrices[carrier.bone] = matrix(way) * self.matrices[carrier.bone];
        }
    }

    /// Takes the cloth along to where a bone of the body is now, from where that is at rest.
    ///
    /// Like the original, this takes the way for one around the middle of the world, also if the cloth has another
    /// [origin](Self::origin). If the body is turned then, the cloth gets to a wrong place, from where it has to come back.
    pub fn follow(&mut self, cloth: &mut Cloth, body: &Body, name: Name) {
        self.hang(body);
        let Some(root) = self.root else { return };
        let is_it = |bone: &usize| self.known[*bone].0 == name && self.in_world(*bone, body).is_some();
        let Some(bone) = (0..self.known.len()).find(is_it) else { return };
        // All bones from there up to the topmost one have to be there.
        let mut above = bone;
        while above != root {
            match self.known[above].1 {
                Some(next) if self.in_world(next, body).is_some() => above = next,
                _ => return,
            }
        }
        let [Some(root), Some(place)] = [root, bone].map(|bone| self.in_world(bone, body)) else { return };
        let (root, rest) = (pose(&root), self.from_root[bone]);
        let moved = after(&between(&root, &pose(&place)), &inverse(&rest));
        let way = after(&after(&root, &moved), &inverse(&root));
        self.teleport(cloth, &way);
        // What hangs on a bone of the body goes along with that. The rest has to be moved.
        for own in self.chain.iter_mut().filter_map(|chained| chained.own.as_mut()) {
            if own.parent.is_none() {
                let way = Transform { rotation: Mat3::from_quat(way.rotation), translation: way.position, scale: 1.0 };
                own.local = whole(body).inverse() * (way * own.world);
            }
        }
        self.hang(body);
    }

    /// Starts a step: gets the bones from the body, as far as the time has gone. `starts_to_fall` says whether the cloth
    /// only followed the bones until now.
    pub fn begin_step(&mut self, cloth: &mut Cloth, body: &Body, limits: &Limits, starts_to_fall: bool) {
        self.steps += 1;
        if self.steps == 1 {
            self.take_targets(cloth, body, limits, starts_to_fall);
        }
        let whole = self.frame.rest[0] + self.frame.length;
        let part = self.steps as f32 * self.frame.step / whole;
        for (bone, _) in self.needs.iter().enumerate().filter(|(_, needed)| **needed) {
            let target = self.targets[bone];
            let place = if self.is_first_frame { target } else { blend(&self.last[bone], &target, part) };
            self.matrices[bone] = matrix(&place);
        }
        if starts_to_fall {
            cloth.place_colliders(&self.matrices);
            cloth.start_to_carry(&self.matrices);
        }
    }

    /// Looks where the body has the bones at the end of a frame.
    fn take_targets(&mut self, cloth: &mut Cloth, body: &Body, limits: &Limits, starts_to_fall: bool) {
        self.hang(body);
        let mut root = REST;
        if let Some(found) = self.root.and_then(|root| self.in_world(root, body)) {
            root = pose(&found);
            let way = root.position.distance_squared(self.previous_root.position);
            let turn = root.rotation.angle_between(self.previous_root.rotation);
            if way > limits.longest_way * limits.longest_way || turn > limits.largest_turn {
                let [old, new] = [self.previous_root, root].map(|place| self.near_origin(&place));
                self.teleport(cloth, &after(&new, &inverse(&old)));
            }
            self.previous_root = root;
        }

        let time = self.frame.rest[0] + self.frame.length;
        let longest_way = METER * limits.fastest_bone * time;
        for bone in 0..self.targets.len() {
            if !self.needs[bone] {
                continue;
            }
            let found = self.in_world(bone, body).map(|found| pose(&found));
            let target = found.unwrap_or_else(|| after(&root, &self.from_root[bone]));
            let target = self.near_origin(&target);
            let way = target.position.distance_squared(self.last[bone].position);
            if !self.is_first_frame && (starts_to_fall || way > longest_way * longest_way) {
                cloth.slowdown = 1.0;
            }
            self.targets[bone] = target;
        }
    }

    fn near_origin(&self, place: &Pose) -> Pose {
        Pose { position: place.position - self.origin, ..*place }
    }

    /// Ends a step. After the last one of a frame, the cloth's own bones are at their new places.
    pub fn end_step(&mut self, body: &Body) {
        if self.steps == self.frame.steps {
            self.move_own(body);
            for (bone, last) in self.last.iter_mut().enumerate() {
                if self.needs[bone] {
                    *last = pose_of(&self.matrices[bone]);
                }
            }
            self.is_first_frame = false;
        }
        for chained in &mut self.chain {
            chained.before = pose_of(&self.matrices[chained.bone]);
        }
        self.is_first_step = false;
    }

    /// Puts the cloth's own bones where they are at the end of the frame. The steps did not quite reach that, so this
    /// guesses that everything goes on as in the last one.
    fn move_own(&mut self, body: &Body) {
        let part = self.frame.rest[1] / self.frame.step + 1.0;
        for chained in &mut self.chain {
            let place = pose_of(&self.matrices[chained.bone]);
            chained.now = if self.is_first_step { place } else { blend(&chained.before, &place, part) };
        }
        for index in 0..self.chain.len() {
            let ChainBone { now, own: Some(own), .. } = self.chain[index] else { continue };
            let above = self.parent_in_world(own, body);
            let world = match own.parent.map(|parent| self.chain[parent]) {
                Some(parent) => {
                    // Only how it lies to its parent is from the cloth, as the body may be elsewhere by now.
                    let local = transform(&between(&parent.now, &now));
                    let stretch = Mat3::from_diagonal(parent.size.unwrap_or(Vec3::ONE));
                    let rotation = stretch * local.rotation;
                    above * Transform { rotation, translation: stretch * local.translation, scale: 1.0 }
                }
                None => {
                    let Transform { rotation, translation, .. } = transform(&now);
                    Transform { rotation, translation: translation + self.origin, scale: own.world.scale }
                }
            };
            self.chain[index].own = Some(OwnBone { world, local: above.inverse() * world, ..own });
        }
    }
}

/// The bones that operators move, and those that they hang on, in the order of the skeleton.
fn chain(skeleton: &[Bone], fabric: &Fabric, body: &Body, rest: &[Pose], in_model: &[Pose]) -> Vec<ChainBone> {
    let moved: Vec<_> = fabric.operators.iter().flat_map(|operator| operator.moved_bones()).collect();
    let mut bones: Vec<_> =
        moved.iter().filter_map(|&bone| skeleton[bone].parent).chain(moved.iter().copied()).collect();
    bones.sort_unstable();
    bones.dedup();
    let is_there = |bone: usize| moved.contains(&bone) || body.bone(bone).is_some();
    let place_of = |bone| bones.iter().position(|&found| found == bone);
    let chain = bones.iter().map(|&bone| {
        let own = moved.contains(&bone).then(|| {
            let parent = skeleton[bone].parent.filter(|&parent| is_there(parent)).and_then(place_of);
            let local = transform(if parent.is_some() { &rest[bone] } else { &in_model[bone] });
            OwnBone { parent, local, world: Transform::IDENTITY }
        });
        ChainBone { bone, before: REST, now: REST, size: None, own }
    });
    chain.collect()
}

/// What bones without a parent hang on: the first bone of the skeleton, or if the body does not have that, the body.
fn whole(body: &Body) -> Transform {
    body.bone(0).unwrap_or(body.place)
}

/// A pose that leaves everything where it is.
const REST: Pose = Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY };

/// Where something is, without its size.
pub fn pose(place: &Transform) -> Pose {
    Pose { position: place.translation, rotation: Quat::from_mat3(&place.rotation).normalize() }
}

fn pose_of(place: &Affine3A) -> Pose {
    Pose { position: place.translation.into(), rotation: Quat::from_mat3a(&place.matrix3).normalize() }
}

fn transform(pose: &Pose) -> Transform {
    Transform { rotation: Mat3::from_quat(pose.rotation.normalize()), translation: pose.position, scale: 1.0 }
}

/// Where something is that has a place in the space of something else.
fn after(parent: &Pose, child: &Pose) -> Pose {
    Pose { position: parent.position + parent.rotation * child.position, rotation: parent.rotation * child.rotation }
}

fn inverse(pose: &Pose) -> Pose {
    let rotation = pose.rotation.conjugate();
    Pose { position: rotation * -pose.position, rotation }
}

/// Where something is in the space of something else.
fn between(parent: &Pose, child: &Pose) -> Pose {
    after(&inverse(parent), child)
}

/// What is between two poses: the first for 0, the second for 1, and beyond that for more.
fn blend(from: &Pose, to: &Pose, part: f32) -> Pose {
    // Rotations take the shorter way.
    let end = if from.rotation.dot(to.rotation) < 0.0 { -to.rotation } else { to.rotation };
    Pose {
        position: from.position.lerp(to.position, part),
        rotation: (from.rotation * (1.0 - part) + end * part).normalize(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use f4_animation::{Placement, skeleton::Bone};
    use f4_core::{maths::Transform, name::Name};
    use f4_physics::cloth::{Buffer, Cloth, Fabric, Operator, fabric::BoneOnTriangle};
    use glam::{Affine3A, Vec3};

    use super::{Body, Bones, Frame, Limits, pose};

    const STEP: f32 = 0.25;

    /// A root, a chest above it, and two bones of the cloth, one below the other.
    fn skeleton() -> Vec<Bone> {
        let bones = [("Root", None, Vec3::ZERO), ("Chest", Some(0), Vec3::Z * 10.0)];
        let own = [("Cloth1", Some(1), Vec3::Y * 2.0), ("Cloth2", Some(2), Vec3::NEG_Z)];
        let bones = bones.into_iter().chain(own).map(|(name, parent, translation)| Bone {
            name: Name::new(name),
            parent,
            rest: Placement { translation, ..Placement::IDENTITY },
            is_position_locked: false,
        });
        bones.collect()
    }

    fn fabric() -> Fabric {
        let moved = |bone| BoneOnTriangle { bone, triangle: 0, offset: Affine3A::IDENTITY };
        Fabric {
            rest: vec![Vec3::ZERO],
            operators: vec![Operator::MoveBones { from: Buffer::Particles, bones: vec![moved(2), moved(3)] }],
            needs: vec![false; 4],
            ..Fabric::default()
        }
    }

    fn at(translation: Vec3) -> Transform {
        Transform { translation, ..Transform::IDENTITY }
    }

    /// The root and the chest at some places.
    fn body(places: &[Option<Transform>]) -> Body<'_> {
        Body { place: places[0].unwrap_or_default(), bones: places }
    }

    fn new(body: &Body) -> (Bones, Cloth) {
        let fabric = fabric();
        (Bones::new(&skeleton(), &fabric, body), Cloth::new(Arc::new(fabric), &pose(&body.place)))
    }

    fn frame(rest: [f32; 2], steps: u32) -> Frame {
        Frame { rest, length: steps as f32 * STEP + rest[1] - rest[0], step: STEP, steps, slowdown: 1.0 }
    }

    fn worlds(bones: &Bones) -> Vec<(usize, Vec3)> {
        bones.moved().map(|(bone, world)| (bone, world.translation)).collect()
    }

    #[test]
    fn bones_of_cloth_go_along_with_the_body() {
        let (mut bones, _) = new(&body(&[Some(at(Vec3::ZERO)), Some(at(Vec3::Z * 12.0))]));
        assert_eq!(worlds(&bones), [(2, Vec3::new(0.0, 2.0, 12.0)), (3, Vec3::new(0.0, 2.0, 11.0))]);
        bones.hang(&body(&[Some(at(Vec3::ZERO)), Some(at(Vec3::X))]));
        assert_eq!(worlds(&bones), [(2, Vec3::new(1.0, 2.0, 0.0)), (3, Vec3::new(1.0, 2.0, -1.0))]);
    }

    #[test]
    fn a_missing_bone_is_where_it_would_be_at_rest() {
        let places = [Some(at(Vec3::X))];
        let body = body(&places);
        let (mut bones, mut cloth) = new(&body);
        // Without the chest, its bone hangs on the whole body, at the height of the chest.
        assert_eq!(worlds(&bones)[0], (2, Vec3::new(1.0, 2.0, 10.0)));
        bones.begin_frame(frame([0.0; 2], 1));
        bones.begin_step(&mut cloth, &body, &Limits::default(), false);
        assert_eq!(bones.matrices[1].translation, Vec3::new(1.0, 0.0, 10.0).into());
    }

    #[test]
    fn bones_go_on_for_the_time_after_the_last_step() {
        let places = [Some(at(Vec3::ZERO)); 2];
        let body = body(&places);
        let (mut bones, mut cloth) = new(&body);
        bones.begin_frame(frame([0.0, STEP / 2.0], 2));
        for step in 1..=2 {
            bones.begin_step(&mut cloth, &body, &Limits::default(), false);
            bones.matrices[2].translation = Vec3::new(step as f32, 0.0, 0.0).into();
            bones.end_step(&body);
        }
        // One unit in each step, and half a step more.
        assert_eq!(worlds(&bones)[0], (2, Vec3::new(2.5, 0.0, 0.0)));
    }

    #[test]
    fn steps_lie_between_the_frames() {
        let places = |x: f32| [Some(at(Vec3::X * x)); 2];
        let (mut bones, mut cloth) = new(&body(&places(0.0)));
        let mut run = |places: &[Option<Transform>], frame: Frame| -> Vec<f32> {
            bones.begin_frame(frame);
            let steps = (0..frame.steps).map(|_| {
                bones.begin_step(&mut cloth, &body(places), &Limits::default(), false);
                bones.end_step(&body(places));
                bones.matrices[1].translation.x
            });
            steps.collect()
        };
        assert_eq!(run(&places(0.0), frame([0.0; 2], 1)), [0.0]);
        // Four steps of time, of which three are done.
        assert_eq!(run(&places(8.0), frame([0.0, STEP], 3)), [2.0, 4.0, 6.0]);
        // Two units are left for two steps, as one of them is from the frame before.
        assert_eq!(run(&places(8.0), frame([STEP, 0.0], 2)), [7.0, 8.0]);
    }

    #[test]
    fn jumps_take_the_cloth_along() {
        for (way, follows) in [(90.0, false), (110.0, true), (31_000.0, true)] {
            let places = |x: f32| [Some(at(Vec3::X * x)); 2];
            let (mut bones, mut cloth) = new(&body(&places(0.0)));
            let to = places(way);
            bones.recenter(&mut cloth, &body(&to));
            bones.begin_frame(frame([0.0; 2], 1));
            bones.begin_step(&mut cloth, &body(&to), &Limits::default(), false);
            let from_bone = cloth.particles.positions[0].x - bones.matrices[1].translation.x;
            assert_eq!(from_bone, if follows { 0.0 } else { -way }, "{way}");
        }
    }

    #[test]
    fn large_bones_stretch_what_hangs_on_them() {
        let places = [Some(at(Vec3::ZERO)); 2];
        let body = body(&places);
        let (mut bones, mut cloth) = new(&body);
        bones.set_sizes(|name| (name == Name::new("Chest")).then_some(Vec3::new(1.0, 2.0, 1.0)));
        bones.begin_frame(frame([0.0; 2], 1));
        bones.begin_step(&mut cloth, &body, &Limits::default(), false);
        bones.matrices[2].translation = (Vec3::ONE * 3.0).into();
        bones.end_step(&body);
        assert_eq!(worlds(&bones)[0], (2, Vec3::new(3.0, 6.0, 3.0)));
    }

    #[test]
    fn cloth_follows_a_bone_by_name() {
        let places = [Some(at(Vec3::ZERO)), Some(at(Vec3::new(5.0, 0.0, 10.0)))];
        let body = body(&places);
        let (mut bones, mut cloth) = new(&body);
        bones.follow(&mut cloth, &body, Name::new("Head"));
        assert_eq!(cloth.particles.positions, [Vec3::ZERO]);
        // The chest is 5 units beside its place at rest.
        bones.follow(&mut cloth, &body, Name::new("Chest"));
        assert_eq!(cloth.particles.positions, [Vec3::X * 5.0]);
    }
}
