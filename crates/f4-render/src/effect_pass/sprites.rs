//! Particles as squares that face the camera.

use std::sync::Arc;

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::{
    particles::{ParticleData, ParticleSystem},
    shape::{VertexLayout, VertexPart},
};
use glam::{Quat, Vec3, Vec4};
use half::f16;
use wgpu::Device;

use crate::{FrameBuffer, View, mesh::Mesh};

/// A particle as one sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Where it is, in the space of its system.
    pub position: Vec3,
    /// How far it moves in a second.
    pub velocity: Vec3,
    /// Its color, from 0 to 1. The last number is how solid it is.
    pub color: Vec4,
    /// Half of its width.
    pub size: f32,
    /// How far it is turned on the picture.
    pub angle: f32,
    /// The part of the texture that it shows.
    pub frame: u8,
    /// How much of its life is over.
    pub part_of_life: f32,
}

/// What the particles of a system have in common.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprites {
    /// The parts of the texture for the frames: left, width, top and height.
    pub frames: Vec<Vec4>,
    /// Their width as a part of the height, when they are slow or if their speed does not change it.
    pub aspect: f32,
    /// How their speed changes that.
    pub stretch: Option<Stretch>,
    /// Which way is up for them.
    pub orientation: Orientation,
    /// How they fade near the camera and far away.
    pub fade: DistanceFade,
}

/// How the shape of a particle depends on its speed on the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// The width as a part of the height when it is fast.
    pub aspect: f32,
    /// Up to which speed a particle is slow, and from which one on it is fast.
    pub speeds: [f32; 2],
}

/// Which way is up for a particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// That of the picture.
    Upright,
    /// Each is turned by its own angle.
    Turned,
    /// Where it flies to.
    AlongFlight,
}

/// How particles fade with their distance from the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DistanceFade {
    /// From where on they are gone.
    pub far_end: f32,
    /// Where they start to fade far away. They do not if this is 0.
    pub far_start: f32,
    /// Where they start to fade near the camera.
    pub near_start: f32,
    /// Up to where they are gone.
    pub near_end: f32,
}

impl DistanceFade {
    /// How visible something at a distance is, from 0 to 1.
    pub fn at(&self, distance: f32) -> f32 {
        let &Self { far_end, far_start, near_start, near_end } = self;
        let fades_far_away = far_start > 0.0;
        if distance <= near_end || fades_far_away && distance >= far_end {
            0.0
        } else if fades_far_away && distance >= far_start {
            1.0 - (distance - far_start) / (far_end - far_start)
        } else if distance <= near_start {
            (distance - near_end) / (near_start - near_end)
        } else {
            1.0
        }
    }
}

impl Stretch {
    /// The width as a part of the height at a speed, if it is `slow_aspect` for slow particles.
    fn aspect_at(&self, speed: f32, slow_aspect: f32) -> f32 {
        let [slow, fast] = self.speeds;
        let speed = if speed > fast { fast } else { speed.max(slow) };
        slow_aspect + (speed - slow) / (fast - slow) * (self.aspect - slow_aspect)
    }
}

/// Two directions on the picture, in the space of the particles.
#[derive(Clone, Copy)]
struct Axes {
    right: Vec3,
    up: Vec3,
}

impl Axes {
    /// The part of a velocity that one sees on the picture.
    fn on_picture(self, velocity: Vec3) -> Vec3 {
        self.up * velocity.dot(self.up) + self.right * velocity.dot(self.right)
    }
}

/// What one camera sees of something that is different in each picture, such as particles as squares.
pub struct Squares {
    /// Its triangles.
    pub mesh: Arc<Mesh>,
    /// Where the mesh is in the world.
    pub place: Transform,
}

impl Sprites {
    /// More particles than this are not drawn.
    const MOST: usize = 1024;

    /// The parts of a corner: the position with the number of the frame as 16-bit floats, the color, the part of its life
    /// that is over, and the place in the texture.
    const LAYOUT: VertexLayout = {
        const WORDS: u64 = 5;
        /// Each part with the word at which it starts.
        const PARTS: [(VertexPart, u64); 4] =
            [(VertexPart::Position, 0), (VertexPart::Color, 2), (VertexPart::Eye, 3), (VertexPart::Texture, 4)];
        let mut bits = WORDS;
        let mut index = 0;
        while index < PARTS.len() {
            let (part, word) = PARTS[index];
            let part = part as u64;
            bits |= word << (4 + part * 4) | 1 << (44 + part);
            index += 1;
        }
        VertexLayout { bits }
    };

    /// What a mesh file says about the particles of a system.
    pub fn new(system: &ParticleSystem, data: &ParticleData) -> Self {
        const ALONG_FLIGHT: u16 = 1 << 0;
        const STRETCHED: u16 = 1 << 8;
        let has = |flag| data.aspect_flags & flag != 0;
        let [far_end, far_start, near_start, near_end] = system.fade.map(f32::from);
        Self {
            frames: data.frames.clone(),
            aspect: data.aspect,
            stretch: has(STRETCHED).then_some(Stretch { aspect: data.fast_aspect, speeds: data.speeds }),
            orientation: if data.parts.angles {
                Orientation::Turned
            } else if has(ALONG_FLIGHT) {
                Orientation::AlongFlight
            } else {
                Orientation::Upright
            },
            fade: DistanceFade { far_end, far_start, near_start, near_end },
        }
    }

    /// Puts particles on the graphics card as a camera sees them in a picture. `bound` is a sphere around them in the space of their
    /// system, and `place` is where that space is in the world.
    pub fn squares(
        &self,
        (device, frame): (&Device, &FrameBuffer),
        sprites: &[Sprite],
        bound: Sphere,
        place: &Transform,
        view: &View,
    ) -> Squares {
        let corners = self.corners(sprites, bound.center, place, view);
        let count = corners.len() / (4 * Self::LAYOUT.size());
        let triangles: Vec<_> = (0..count as u16)
            .flat_map(|square| [[0, 1, 2], [0, 2, 3]].map(|triangle| triangle.map(|corner| square * 4 + corner)))
            .collect();
        // Corners have few digits, so they are relative to the middle.
        let around_middle = Sphere { center: Vec3::ZERO, ..bound };
        let middle = Transform { translation: bound.center, ..Transform::IDENTITY };
        Squares {
            mesh: Arc::new(Mesh::for_picture((device, frame), &corners, &triangles, Self::LAYOUT, around_middle)),
            place: *place * middle,
        }
    }

    /// The four corners of each particle relative to `middle`, with the farthest particle first.
    pub fn corners(&self, sprites: &[Sprite], middle: Vec3, place: &Transform, view: &View) -> Vec<u8> {
        /// The corners of the texture, of which the first is at the lower left.
        const TEXTURE: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

        let [right, up, forward] = [0, 1, 2].map(|row| view.view.row(row).truncate());
        let to_space = place.rotation.transpose();
        let axes = Axes { right: to_space * right, up: to_space * up };
        let forward = to_space * forward;
        let depth = |sprite: &Sprite| forward.dot(sprite.position);
        let mut order: Vec<_> = sprites.iter().collect();
        order.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
        order.truncate(Self::MOST);

        let mut corners = Vec::with_capacity(order.len() * 4 * Self::LAYOUT.size());
        for sprite in order {
            let alpha = sprite.color.w * self.fade.at(place.point(sprite.position).distance(view.position));
            let Axes { right, up } = self.sides(sprite, alpha, axes);
            let from_middle = sprite.position - middle;
            // All are from 0 to 1. What is outside becomes the nearest of these.
            let color = sprite.color.with_w(alpha).to_array().map(|part| (part * 255.0) as u8);
            for (corner, texture) in [-right - up, right - up, right + up, up - right].into_iter().zip(TEXTURE) {
                let position = (from_middle + corner).extend(sprite.frame.into()).to_array();
                corners.extend(position.iter().flat_map(|&number| f16::from_f32(number).to_le_bytes()));
                corners.extend(color);
                corners.extend(sprite.part_of_life.to_le_bytes());
                corners.extend(texture.iter().flat_map(|&number| f16::from_f32(number).to_le_bytes()));
            }
        }
        corners
    }

    /// The ways from the middle of a particle to its right and upper side. `axes` are those of the picture.
    fn sides(&self, sprite: &Sprite, alpha: f32, axes: Axes) -> Axes {
        /// Turned particles that are less solid than this are left out.
        const LEAST_ALPHA: f32 = 0.05;

        let on_picture = axes.on_picture(sprite.velocity);
        let aspect = self.stretch.map(|stretch| stretch.aspect_at(on_picture.length(), self.aspect));
        let height = 1.0 / aspect.unwrap_or(self.aspect);
        let (Axes { right, up }, size) = match self.orientation {
            Orientation::Turned => {
                let into_picture = axes.up.cross(axes.right);
                let turn = Quat::from_axis_angle(into_picture.normalize(), sprite.angle);
                let turned = Axes { right: turn * axes.right, up: turn * (axes.up * height) };
                (turned, if alpha > LEAST_ALPHA { sprite.size } else { 0.0 })
            }
            Orientation::AlongFlight => {
                let to_camera = axes.right.cross(axes.up);
                // One that flies straight at the camera has no such direction, and is not seen.
                let up = on_picture.normalize_or_zero();
                (Axes { right: up.cross(to_camera), up: up * height }, sprite.size)
            }
            // Only speed changes the shape of these.
            Orientation::Upright if aspect.is_none() => (axes, sprite.size),
            Orientation::Upright => (Axes { up: axes.up * height, ..axes }, sprite.size),
        };
        Axes { right: right * size, up: up * size }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use glam::{Mat3, Mat4};

    use super::*;

    /// A camera in the middle of the world that looks along its x axis.
    const VIEW: View = View {
        view: Mat4::from_cols_array_2d(&[[0., 0., 1., 0.], [0., 1., 0., 0.], [1., 0., 0., 0.], [0., 0., 0., 1.]]),
        projection: Mat4::IDENTITY,
        position: Vec3::ZERO,
        depths: [1.0, 1000.0],
    };

    fn sprites() -> Sprites {
        Sprites {
            frames: Vec::new(),
            aspect: 1.0,
            stretch: None,
            orientation: Orientation::Upright,
            fade: DistanceFade::default(),
        }
    }

    fn sprite(distance: f32) -> Sprite {
        Sprite {
            position: Vec3::X * distance,
            velocity: Vec3::ZERO,
            color: Vec4::ONE,
            size: 1.0,
            angle: 0.0,
            frame: 0,
            part_of_life: 0.0,
        }
    }

    fn corners(sprites: &Sprites, all: &[Sprite]) -> Vec<u8> {
        sprites.corners(all, Vec3::ZERO, &Transform::IDENTITY, &VIEW)
    }

    #[test]
    fn particles_fade_near_the_camera_and_far_away() {
        let fade = DistanceFade { far_end: 300.0, far_start: 200.0, near_start: 50.0, near_end: 10.0 };
        for (distance, expected) in [
            (0.0, 0.0),
            (10.0, 0.0),
            (20.0, 0.25),
            (50.0, 1.0),
            (199.0, 1.0),
            (200.0, 1.0),
            (275.0, 0.25),
            (300.0, 0.0),
            (1e6, 0.0),
        ] {
            assert_eq!(fade.at(distance), expected, "{distance}");
        }
        // Without numbers, only what is exactly at the camera is gone.
        assert_eq!([0.0, 0.1, 1e6].map(|distance| DistanceFade::default().at(distance)), [0.0, 1.0, 1.0]);
    }

    #[test]
    fn only_so_many_particles_are_drawn_and_the_farthest_first() {
        let all: Vec<_> = (1..=Sprites::MOST as u16 + 1).map(|number| sprite(number.into())).collect();
        let corners = corners(&sprites(), &all);
        let size = Sprites::LAYOUT.size();
        assert_eq!(corners.len(), Sprites::MOST * 4 * size);
        let depth = |corner: usize| f16::from_le_bytes([corners[corner * size], corners[corner * size + 1]]).to_f32();
        assert_eq!([depth(0), depth(4), depth(Sprites::MOST * 4 - 1)], [1025.0, 1024.0, 2.0]);
    }

    #[test]
    fn the_farthest_particle_of_a_turned_system_comes_first() {
        // What is to the right in the system is far away in the world.
        let turned = Transform { rotation: Mat3::from_rotation_y(FRAC_PI_2), ..Transform::IDENTITY };
        let at = |position| Sprite { position, ..sprite(0.0) };
        let (near, far) = (at(Vec3::new(3.0, 0.0, 10.0)), at(Vec3::new(1.0, 0.0, 20.0)));
        let drawn = |all: &[Sprite]| sprites().corners(all, Vec3::ZERO, &turned, &VIEW);
        // The original goes by their places in the system, and has the near one first.
        assert_eq!(drawn(&[near, far]), [drawn(&[far]), drawn(&[near])].concat());
    }

    #[test]
    fn colors_end_where_screens_do() {
        // The original keeps the lowest byte, and has 126, 255, 205 and 254 for these.
        let bright = Sprite { color: Vec4::new(1.5, 1.0, -0.2, 2.0), ..sprite(5.0) };
        assert_eq!(corners(&sprites(), &[bright])[8..12], [255, 255, 0, 255]);
    }

    #[test]
    fn particles_that_fly_at_the_camera_do_not_hide_others() {
        let along_flight = Sprites { orientation: Orientation::AlongFlight, ..sprites() };
        let flying = |distance, velocity| Sprite { velocity, ..sprite(distance) };
        let [at_camera, upwards] = [flying(9.0, -Vec3::X), flying(5.0, Vec3::Y)];
        let size = 4 * Sprites::LAYOUT.size();
        // In the original, all four corners of the nearer one are in its middle then.
        assert_eq!(corners(&along_flight, &[at_camera, upwards])[size..], corners(&along_flight, &[upwards]));
    }

    #[test]
    fn slow_and_fast_particles_have_their_shapes() {
        let stretch = Stretch { aspect: 0.5, speeds: [10.0, 20.0] };
        for (speed, expected) in [(0.0, 2.0), (10.0, 2.0), (15.0, 1.25), (20.0, 0.5), (90.0, 0.5)] {
            assert_eq!(stretch.aspect_at(speed, 2.0), expected, "{speed}");
        }
    }
}
