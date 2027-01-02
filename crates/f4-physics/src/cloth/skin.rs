//! Vertices that follow bones, and bones that follow triangles.
//!
//! These are all [operators](Operator) but the one that lets cloth fall. In a step, the skin puts vertices where the
//! bones of the body have them, particles that are sewn to it go there, and after the others fell, triangles of the cloth
//! say where its own bones are.

use glam::{Affine3A, Mat3A, Vec3, Vec3A};

use super::{
    Buffer, Cloth, Operator,
    fabric::{BoneOnTriangle, Skin, SkinVertex, Solve, Triangle},
};

impl Cloth {
    /// Does what an operator of its fabric says, which is what [`Self::step`] asks for.
    ///
    /// `bones` are those of its skeleton, of which some operators move a few. [`Operator::Simulate`] is left to
    /// `simulate`, which gets the cloth, the bones, into how many parts the time is cut, and what to do in each.
    pub fn run(
        &mut self,
        operator: &Operator,
        bones: &mut [Affine3A],
        simulate: impl FnOnce(&mut Self, &[Affine3A], u32, &[Solve]),
    ) {
        match operator {
            Operator::Skin(skin) => self.skin(skin, bones),
            Operator::Copy { from, to, vertices, with_normals } => self.copy([*from, *to], vertices, *with_normals),
            Operator::Hold { from, particles } => self.hold(*from, particles),
            Operator::Simulate { parts, order } => simulate(self, bones, *parts, order),
            Operator::MoveBones { from, bones: moved } => self.move_bones(*from, moved, bones),
        }
    }

    /// Puts vertices where the bones have them. Their normals are as long as the weights make them.
    fn skin(&mut self, skin: &Skin, bones: &[Affine3A]) {
        let places: Vec<_> = skin.bones.iter().map(|(bone, offset)| chain(&bones[*bone], offset)).collect();
        let vertices = self.vertices_mut(skin.to);
        for vertex in &skin.vertices {
            let place = blend(vertex, &places);
            let number = usize::from(vertex.vertex);
            vertices.positions[number] = put(&place, vertex.position.into()).into();
            vertices.normals[number] = place.transform_vector3(vertex.normal);
        }
    }

    /// Copies vertices from one list to another.
    fn copy(&mut self, [from, to]: [Buffer; 2], vertices: &[[u16; 2]], with_normals: bool) {
        for numbers in vertices {
            let [source, target] = numbers.map(usize::from);
            self.vertices_mut(to).positions[target] = self.vertices(from).positions[source];
            if with_normals {
                self.vertices_mut(to).normals[target] = self.vertices(from).normals[source];
            }
        }
    }

    /// Takes particles along that hang on bones. Where they were before gives them their speed.
    fn hold(&mut self, from: Buffer, particles: &[[u16; 2]]) {
        for numbers in particles {
            let [vertex, particle] = numbers.map(usize::from);
            self.previous[particle] = self.particles.positions[particle];
            self.particles.positions[particle] = self.vertices(from).positions[vertex];
        }
    }

    /// Puts bones where the triangles are that they hang on.
    fn move_bones(&self, from: Buffer, moved: &[BoneOnTriangle], bones: &mut [Affine3A]) {
        let corners = &self.vertices(from).positions;
        for BoneOnTriangle { bone, triangle, offset } in moved {
            let place = space(&self.fabric().triangles[*triangle], corners) * *offset;
            bones[*bone] = Affine3A { matrix3: straighten(&place.matrix3), ..place };
        }
    }
}

/// The place of a point that is in the space of `place`.
///
/// This adds the translation earlier than `glam` does, as the game does it: another order would be rounded in another way.
fn put(place: &Affine3A, point: Vec3A) -> Vec3A {
    let Mat3A { x_axis, y_axis, z_axis } = place.matrix3;
    x_axis * point.x + place.translation + y_axis * point.y + z_axis * point.z
}

/// The place of something in the space of a bone. Rounds like [`put`].
fn chain(bone: &Affine3A, offset: &Affine3A) -> Affine3A {
    Affine3A { matrix3: bone.matrix3 * offset.matrix3, translation: put(bone, offset.translation) }
}

/// The mean of the places of all bones that move a vertex, by their weights.
fn blend(vertex: &SkinVertex, places: &[Affine3A]) -> Affine3A {
    let mut mean = Affine3A::ZERO;
    for &(bone, weight) in vertex.weights.iter().filter(|(_, weight)| *weight > 0.0) {
        let place = &places[usize::from(bone)];
        mean.matrix3 += place.matrix3 * weight;
        mean.translation += place.translation * weight;
    }
    mean
}

/// The space of a triangle, as [`BoneOnTriangle::offset`] describes it.
fn space(triangle: &Triangle, corners: &[Vec3]) -> Affine3A {
    let [a, b, c] = triangle.corners.map(|corner| Vec3A::from(corners[usize::from(corner)]));
    let middle = (a + b + c) * (1.0 / 3.0);
    let (a, b) = (a - middle, b - middle);
    Affine3A { matrix3: Mat3A::from_cols(a, b, a.cross(b)), translation: middle }
}

/// Makes a turn out of stretched axes. The third keeps its direction, and the first gives way until all have right angles.
///
/// Axes without a length stay so, as in a triangle whose corners are on one line.
fn straighten(axes: &Mat3A) -> Mat3A {
    let z = axes.z_axis;
    let y = z.cross(axes.x_axis);
    let x = y.cross(z);
    Mat3A::from_cols(x.normalize_or_zero(), y.normalize_or_zero(), z.normalize_or_zero())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::{Affine3A, Mat3, Quat, Vec3};

    use super::{
        super::fabric::{BoneOnTriangle, Skin, SkinVertex, Solve, Triangle},
        Buffer, Cloth, Operator,
    };
    use crate::{body::Pose, cloth::Fabric};

    const SCRATCH: Buffer = Buffer::Scratch(0);

    /// Three particles in a triangle around the middle of the world, and three vertices elsewhere.
    fn cloth() -> Cloth {
        let fabric = Fabric {
            rest: vec![Vec3::new(3.0, 0.0, 0.0), Vec3::new(0.0, 3.0, 0.0), Vec3::new(-3.0, -3.0, 0.0)],
            triangles: vec![Triangle { corners: [0, 1, 2], is_flipped: false }],
            scratch: vec![3],
            ..Fabric::default()
        };
        Cloth::new(Arc::new(fabric), &Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY })
    }

    fn run(cloth: &mut Cloth, operator: &Operator, bones: &mut [Affine3A]) {
        cloth.run(operator, bones, |_, _, _, _| panic!("no time goes by"));
    }

    /// A quarter turn to the left, which moves X to Y and Y to the other side of X.
    fn quarter() -> Mat3 {
        Mat3::from_cols(Vec3::Y, Vec3::NEG_X, Vec3::Z)
    }

    #[test]
    fn vertices_are_between_their_bones() {
        let mut cloth = cloth();
        let mut bones = [Affine3A::from_translation(Vec3::Z * 8.0), Affine3A::from_translation(Vec3::Y)];
        let vertex = |vertex, weights| SkinVertex { vertex, position: Vec3::X, normal: Vec3::X, weights };
        let skin = Skin {
            to: SCRATCH,
            // The bones of the skin are in another order than those of the body.
            bones: vec![(1, Affine3A::from_mat3_translation(quarter(), Vec3::X)), (0, Affine3A::IDENTITY)],
            vertices: vec![
                vertex(2, [(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]),
                vertex(0, [(0, 0.5), (1, 0.5), (0, 0.0), (0, 0.0)]),
            ],
        };
        run(&mut cloth, &Operator::Skin(skin), &mut bones);

        let vertices = cloth.vertices(SCRATCH);
        // The offset turns it to Y and moves it by X, and the bone by Y. The other bone has it at 1, 0, 8.
        assert_eq!(vertices.positions, [Vec3::new(1.0, 1.0, 4.0), Vec3::ZERO, Vec3::new(1.0, 2.0, 0.0)]);
        assert_eq!(vertices.normals, [Vec3::new(0.5, 0.5, 0.0), Vec3::ZERO, Vec3::Y]);
    }

    #[test]
    fn vertices_are_copied_with_normals_if_asked_for() {
        let mut cloth = cloth();
        cloth.particles.normals = vec![Vec3::X, Vec3::Y, Vec3::Z];
        let rest = cloth.particles.positions.clone();
        for with_normals in [false, true] {
            let vertices = vec![[0, 1], [2, 0]];
            let copy = Operator::Copy { from: Buffer::Particles, to: SCRATCH, vertices, with_normals };
            run(&mut cloth, &copy, &mut []);
            let copied = cloth.vertices(SCRATCH);
            assert_eq!(copied.positions, [rest[2], rest[0], Vec3::ZERO]);
            let normals = if with_normals { [Vec3::Z, Vec3::X, Vec3::ZERO] } else { [Vec3::ZERO; 3] };
            assert_eq!(copied.normals, normals);
        }
    }

    #[test]
    fn held_particles_get_a_speed() {
        let mut cloth = cloth();
        let rest = cloth.particles.positions.clone();
        cloth.previous = vec![Vec3::ONE; 3];
        cloth.vertices_mut(SCRATCH).positions[2] = Vec3::Z * 5.0;
        run(&mut cloth, &Operator::Hold { from: SCRATCH, particles: vec![[2, 1]] }, &mut []);
        assert_eq!(cloth.particles.positions, [rest[0], Vec3::Z * 5.0, rest[2]]);
        assert_eq!(cloth.previous, [Vec3::ONE, rest[1], Vec3::ONE]);
    }

    /// Runs the operator for a bone that is above the middle of the triangle by half the length of its third axis.
    fn bone_on_triangle(cloth: &mut Cloth) -> [Affine3A; 2] {
        let offset = Affine3A::from_translation(Vec3::Z * 0.5);
        let bones = vec![BoneOnTriangle { bone: 1, triangle: 0, offset }];
        let mut moved = [Affine3A::IDENTITY; 2];
        run(cloth, &Operator::MoveBones { from: Buffer::Particles, bones }, &mut moved);
        moved
    }

    #[test]
    fn a_bone_has_right_angles_on_any_triangle() {
        let check = |bone: Affine3A, expected: Affine3A| assert!(bone.abs_diff_eq(expected, 1e-6), "{bone}");

        // The third axis is X by Y, each 3 long, so it is 9 long.
        let high = Affine3A::from_translation(Vec3::Z * 4.5);
        let [other, bone] = bone_on_triangle(&mut cloth());
        assert_eq!(other, Affine3A::IDENTITY);
        check(bone, high);

        // The second axis goes to 3, 3, 0 now, but the triangle is as large as before.
        let mut slanted = cloth();
        slanted.particles.positions[1].x = 3.0;
        slanted.particles.positions[2].x = -6.0;
        check(bone_on_triangle(&mut slanted)[1], high);

        let mut turned = cloth();
        turned.particles.positions.iter_mut().for_each(|position| *position = quarter() * *position + Vec3::X);
        check(bone_on_triangle(&mut turned)[1], Affine3A::from_mat3_translation(quarter(), Vec3::new(1.0, 0.0, 4.5)));
    }

    #[test]
    fn a_bone_on_a_line_has_no_axes_but_a_place() {
        let mut cloth = cloth();
        cloth.particles.positions = vec![Vec3::X, Vec3::X * 2.0, Vec3::X * 6.0];
        let [_, bone] = bone_on_triangle(&mut cloth);
        assert_eq!(bone, Affine3A { translation: (Vec3::X * 3.0).into(), ..Affine3A::ZERO });
    }

    #[test]
    fn time_is_left_to_somebody_else() {
        let mut cloth = cloth();
        let operator = Operator::Simulate { parts: 3, order: vec![Solve::Colliders] };
        let mut seen = None;
        cloth.run(&operator, &mut [Affine3A::IDENTITY; 2], |_, bones, parts, order| {
            seen = Some((bones.len(), parts, order.to_vec()));
        });
        assert_eq!(seen, Some((2, 3, vec![Solve::Colliders])));
    }
}
