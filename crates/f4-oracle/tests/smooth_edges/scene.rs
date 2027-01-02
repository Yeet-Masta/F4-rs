//! A made-up place whose edges flicker: thin bars, and leaves with holes, in front of a wall and of the sky.

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    name::Name,
};
use f4_formats::{
    material::{Surface, Tiling},
    nif::{
        Link,
        object::{Object as Named, Placed},
        shape::{Geometry, TriShape, VertexLayout},
    },
    shader::ShaderGroup,
    texture::{Format, Texture as Image},
};
use f4_render::{
    Features, Frame, FrameBuffer, View,
    geometry_pass::{GeometryPass, Material, Object, Slot, Targets, Technique},
    mesh::{Mesh, Pose},
    surface::Look,
    texture::upload,
};
use glam::Vec3;
use wgpu::{CommandEncoder, Texture, TextureFormat, TextureView};

use super::card::Card;

/// How many pixels a picture has in each direction.
pub const SIZE: u32 = 256;

/// The edges of the picture are half as far from its center as what is there.
pub const FRUSTUM: Frustum =
    Frustum { left: -0.5, right: 0.5, top: 0.5, bottom: -0.5, near: 1.0, far: 10_000.0, orthographic: false };

/// Something flat in the world that faces a camera at its usual place.
#[derive(Clone, Copy)]
pub struct Square {
    /// Its middle: how far ahead, up and to the right.
    pub middle: Vec3,
    /// How far its edges are from the middle, to the right and up.
    pub half: [f32; 2],
    /// Red, green and blue.
    pub color: [u8; 3],
    /// Whether it is full of small holes.
    pub has_holes: bool,
}

impl Square {
    pub fn mesh(&self, card: &Card) -> Mesh {
        // 7 times 4 bytes: position at 0 with 32 bits, texture at 4, normal at 5, tangent at 6.
        const LAYOUT: u64 = 7 | 4 << 8 | 5 << 16 | 6 << 20 | 1 << 44 | 1 << 45 | 1 << 47 | 1 << 48 | 1 << 54;
        const ONE: u16 = 0x3c00;
        let byte = |part: f32| ((part + 1.0) / 2.0 * 255.0).round() as u8;
        let (normal, tangent, bitangent) = (Vec3::NEG_X, Vec3::Z, Vec3::Y);
        let [half_width, half_height] = self.half;
        let mut vertices = Vec::new();
        for (x, y) in [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let position = Vec3::Z * half_width * x + Vec3::Y * half_height * y;
            vertices.extend(position.extend(bitangent.x).to_array().iter().flat_map(|part| part.to_le_bytes()));
            let texture = [x > 0.0, y < 0.0].map(|is_far| if is_far { ONE } else { 0 });
            vertices.extend(texture.iter().flat_map(|part| part.to_le_bytes()));
            vertices.extend(normal.extend(bitangent.y).to_array().map(byte));
            vertices.extend(tangent.extend(bitangent.z).to_array().map(byte));
        }
        let shape = TriShape {
            geometry: Geometry {
                placed: Placed {
                    object: Named { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) },
                    flags: 0,
                    transform: Transform::IDENTITY,
                    collision: Link(None),
                },
                bound: Sphere { center: Vec3::ZERO, radius: half_width.hypot(half_height) },
                skin: Link(None),
                shader: Link(None),
                alpha: Link(None),
                layout: VertexLayout { bits: LAYOUT },
            },
            vertex_count: 4,
            vertices,
            triangles: vec![[0, 2, 1], [1, 2, 3]],
        };
        Mesh::new(&card.device, &shape)
    }

    /// Its color, and holes in places that look like chance.
    fn texture(&self, card: &Card) -> TextureView {
        const PIXELS: u32 = 64;
        let [red, green, blue] = self.color;
        // Some leaves have four pixels to each side, others one.
        let large = |pixel: u32| pixel % PIXELS / 4 + pixel / PIXELS / 4 * (PIXELS / 4);
        let is_hole = |pixel: u32| {
            let leaf = if pixel < PIXELS * PIXELS / 2 { large(pixel) } else { pixel };
            self.has_holes && leaf.wrapping_mul(0x9e37_79b1) >> 30 > 1
        };
        let pixels = (0..PIXELS * PIXELS).flat_map(|pixel| [blue, green, red, if is_hole(pixel) { 0 } else { 255 }]);
        picture(card, PIXELS, pixels.collect(), true)
    }
}

/// A texture from blue, green, red and how solid each pixel is.
pub fn picture(card: &Card, size: u32, data: Vec<u8>, has_colors: bool) -> TextureView {
    let image = Image { width: size, height: size, levels: 1, sides: 1, format: Format::Bgra8, data };
    upload(&card.device, &card.queue, &image, has_colors)
}

/// Where the camera of a scene stands. Places of squares count from here.
pub const ORIGIN: Vec3 = Vec3::new(-85_800.0, 82_200.0, 7_500.0);

/// A camera that looks along the x axis, with y up and z to the right, from a place relative to the usual one.
pub fn view_from(camera: Transform) -> View {
    View::new(&Transform { translation: ORIGIN + camera.translation, ..camera }, &FRUSTUM)
}

/// Draws squares with the game's shaders.
pub struct Scene<'a> {
    card: &'a Card,
    pass: GeometryPass<'a>,
    squares: Vec<(Square, Mesh)>,
    frame: FrameBuffer,
}

impl<'a> Scene<'a> {
    pub fn new(card: &'a Card, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer, squares: &[Square]) -> Self {
        Self {
            card,
            pass: GeometryPass::new(&card.device, &card.queue, groups, frame).unwrap(),
            squares: squares.iter().map(|square| (*square, square.mesh(card))).collect(),
            frame: frame.clone(),
        }
    }

    /// Draws everything. `moved` says how far all squares have moved since the last picture.
    pub fn draw(&mut self, commands: &mut CommandEncoder, frame: &Frame, moved: Vec3) -> Targets {
        let card = self.card;
        self.frame.set(&card.queue, frame);
        let [flat, gloss] =
            [[255, 128, 128, 255], [255; 4]].map(|color: [u8; 4]| picture(card, 1, color.to_vec(), false));
        let mut look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
        let objects: Vec<Object<'_>> = self
            .squares
            .iter()
            .map(|(square, mesh)| {
                look.alpha_threshold = if square.has_holes { 128 } else { 0 };
                let holes = if square.has_holes { Technique::ALPHA_TEST } else { Technique::empty() };
                let color = square.texture(card);
                let material = Material {
                    technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS | holes,
                    look: &look,
                    textures: &[(Slot::Diffuse, &color), (Slot::Normal, &flat), (Slot::SmoothSpecular, &gloss)],
                    tiling: Tiling { u: false, v: false },
                    two_sided: false,
                };
                let now = Transform { translation: ORIGIN + square.middle, ..Transform::IDENTITY };
                let before = Transform { translation: now.translation - moved, ..now };
                self.pass.prepare(mesh, &material, [Pose::from(&now), Pose::from(&before)]).unwrap()
            })
            .collect();
        let targets = Targets::new(&card.device, SIZE, SIZE);
        self.pass.draw(commands, &targets, &frame.view, &objects);
        targets
    }

    /// The colors of what was drawn, as if it were a finished picture.
    pub fn colors(&self, commands: &mut CommandEncoder, drawn: &Targets) -> Texture {
        let picture = self.card.empty_image([SIZE; 2], TextureFormat::Rgba8Unorm);
        commands.copy_texture_to_texture(drawn.images[0].as_image_copy(), picture.as_image_copy(), picture.size());
        picture
    }
}
