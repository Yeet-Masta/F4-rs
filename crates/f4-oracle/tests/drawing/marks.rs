//! Marks of hits, and glows: what the game tells its shaders, and pictures with computed colors.

mod game;
mod skin;

use f4_core::maths::Transform;
use f4_formats::{
    material::{Blend, Surface, Tiling},
    nif::shape::TriShape,
    shader::{ShaderGroup, read_shaders},
};
use f4_render::{
    Features, Frame, FrameBuffer, View, draw_layers,
    effect_pass::{self, EffectPass, Prepared},
    geometry_pass::{self, GeometryPass, Object, Targets, Technique},
    light::{LightPass, LightTargets},
    mark_pass::{
        Look, Mark, MarkPass, Material, Moving, Relief, Slot,
        glow::{self, GlowPass, Kind},
        skin::{TILING, look as skin_look, mesh as skin_mesh},
    },
    mesh::{Mesh, Pose},
    surface,
};
use glam::{Mat3, Vec2, Vec3, Vec4};
use wgpu::{CommandEncoderDescriptor, Device, Queue, TextureView};

use super::{
    COLORS, NIGHT, OTHER_COLOR, SIZE, frame_of, from_small, from_srgb, lights_of, pixels, processor, shaders, square,
    texture, texture_with_holes, view_from, with_bones,
};

const CAMERA: Vec3 = Vec3::new(700.0, 800.0, 900.0);
/// How solid the textures of marks are.
const ALPHA: u8 = 204;

fn linear(color: [u8; 3]) -> Vec3 {
    Vec3::from(color.map(from_srgb))
}

/// What all pictures need.
struct Studio<'a> {
    device: &'a Device,
    queue: &'a Queue,
    groups: &'a [ShaderGroup<'a>],
    view: View,
    frame: Frame,
    frame_buffer: FrameBuffer,
}

/// Runs a test with a camera that looks along the x axis.
fn in_studio(test: impl FnOnce(&Studio<'_>)) {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let view = view_from(&Transform { translation: CAMERA, ..Transform::IDENTITY });
    let frame = frame_of(view);
    let frame_buffer = FrameBuffer::new(&device);
    frame_buffer.set(&queue, &frame);
    test(&Studio { device: &device, queue: &queue, groups: &groups, view, frame, frame_buffer });
}

/// Something with one color that is drawn before its marks.
struct Solid {
    mesh: Mesh,
    color: [u8; 3],
    place: Transform,
    bones: Vec<Transform>,
}

impl Solid {
    fn pose(&self) -> Pose<'_> {
        Pose { place: &self.place, bones: &self.bones }
    }
}

impl Studio<'_> {
    fn square(&self, half_width: f32, half_height: f32) -> Mesh {
        Mesh::new(self.device, &facing_camera(half_width, half_height))
    }

    fn view_of(&self, colors: [[u8; 4]; 4], has_colors: bool) -> TextureView {
        texture_with_holes(self.device, self.queue, colors, has_colors)
    }

    /// The color of a mark, a flat surface, one of full height, and how it shines.
    fn textures(&self, colors: [[u8; 3]; 4], alpha: u8) -> [(Slot, TextureView); 4] {
        let colors = colors.map(|[red, green, blue]| [red, green, blue, alpha]);
        [
            (Slot::Color, self.view_of(colors, true)),
            (Slot::Normal, self.view_of([[128, 128, 255, 255]; 4], false)),
            (Slot::Height, self.view_of([[255; 4]; 4], false)),
            (Slot::SmoothSpecular, self.view_of([[180, 90, 0, 255]; 4], false)),
        ]
    }

    fn object<'m>(&self, pass: &mut GeometryPass<'_>, solid: &'m Solid) -> Object<'m> {
        use geometry_pass::Slot;
        let color = texture(self.device, self.queue, [solid.color; 4], true);
        let normals = texture(self.device, self.queue, [[128, 128, 255]; 4], false);
        let gloss = texture(self.device, self.queue, [[20, 40, 0]; 4], false);
        let mut technique = Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS;
        technique.set(Technique::SKINNED, !solid.bones.is_empty());
        let material = geometry_pass::Material {
            technique,
            look: &plain(),
            textures: &[(Slot::Diffuse, &color), (Slot::Normal, &normals), (Slot::SmoothSpecular, &gloss)],
            tiling: Tiling { u: false, v: false },
            two_sided: true,
        };
        pass.prepare(&solid.mesh, &material, [solid.pose(); 2]).unwrap()
    }

    /// The images of the geometry pass after marks were drawn on things. The first thing is a wall, and the others move.
    fn draw(&self, frame: &Frame, solids: &[Solid], marks: &[Mark<'_>]) -> [Vec<[u8; 4]>; 6] {
        let mut pass = GeometryPass::new(self.device, self.queue, self.groups, &self.frame_buffer).unwrap();
        let mut mark_pass = MarkPass::new(self.device, self.groups).unwrap();
        let objects: Vec<_> = solids.iter().map(|solid| self.object(&mut pass, solid)).collect();
        let parts: Vec<_> = solids[1..].iter().map(|solid| [(&solid.mesh, solid.pose())]).collect();
        let moving: Vec<_> =
            solids[1..].iter().zip(&parts).map(|(solid, parts)| Moving { place: &solid.place, parts }).collect();
        let targets = Targets::new(self.device, SIZE as u32, SIZE as u32);
        let mut commands = self.device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &self.view, &objects);
        mark_pass.draw(&mut commands, &targets, (frame, 0.0), marks, &moving).unwrap();
        pixels(self.device, self.queue, commands, targets.images.each_ref())
    }
}

/// A square around the origin that faces against the x axis, with z to the right and y up.
fn facing_camera(half_width: f32, half_height: f32) -> TriShape {
    square(Vec3::ZERO, Vec3::Z * half_width, Vec3::Y * half_height, -Vec3::X)
}

fn plain() -> surface::Look {
    surface::Look::new(Features::empty(), &Surface::read(b"{}").unwrap())
}

/// How the box of a mark is turned on such a square, with its picture upright.
fn onto_square() -> Mat3 {
    Mat3::from_cols(Vec3::Z, -Vec3::Y, Vec3::X)
}

fn mark<'a>(material: &'a Material<'a>, place: Vec3, size: Vec3) -> Mark<'a> {
    Mark { material, place, rotation: onto_square(), size, quarter: None, visibility: 1.0, on: None, light: Vec3::ZERO }
}

/// The pixel where one sees a place.
fn pixel_of(place: Vec3) -> usize {
    let from_camera = place - CAMERA;
    let [x, y] = [from_camera.z, -from_camera.y].map(|part| ((part / from_camera.x + 0.5) * SIZE as f32) as usize);
    y * SIZE + x
}

fn color_at(image: &[[u8; 4]], place: Vec3) -> Vec3 {
    let [red, green, blue, _] = image[pixel_of(place)];
    linear([red, green, blue])
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn marks_fall_on_what_is_in_their_box() {
    in_studio(|studio| {
        let rotation = Mat3::from_rotation_z(0.5) * Mat3::from_rotation_y(0.4);
        let wall = Transform { rotation, translation: CAMERA + Vec3::X * 100.0, scale: 1.0 };
        let textures = studio.textures(COLORS, ALPHA);
        let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
        let [usual, darker] =
            [false, true].map(|multiplies| Material { look: Look { relief: None, multiplies }, textures });
        let at = |material, right: f32, behind: f32| {
            let mark = mark(material, wall.point(Vec3::new(behind, 0.0, right)), Vec3::new(10.0, 20.0, 16.0));
            Mark { rotation: wall.rotation * mark.rotation, ..mark }
        };
        let marks = [
            Mark { visibility: 0.5, ..at(&usual, -24.0, 0.0) },
            Mark { quarter: Some(1), ..at(&usual, -8.0, 0.0) },
            at(&darker, 8.0, 0.0),
            // One box ends before the wall, and another begins behind it.
            at(&usual, 24.0, -8.5),
            at(&usual, 24.0, 8.5),
        ];
        let solids = [Solid { mesh: studio.square(70.0, 70.0), color: OTHER_COLOR, place: wall, bones: Vec::new() }];
        let images = studio.draw(&studio.frame, &solids, &marks);
        let before = studio.draw(&studio.frame, &solids, &[]);
        let old = linear(OTHER_COLOR);
        let alpha = f32::from(ALPHA) / 255.0;
        for (quarter, color) in COLORS.into_iter().enumerate() {
            let new = linear(color);
            let (right, up) = ([-2.4, 2.4][quarter % 2], [4.5, -4.5][quarter / 2]);
            let expected = [
                (-24.0, old.lerp(new, alpha * 0.5)),
                (-8.0, old.lerp(linear(COLORS[1]), alpha)),
                (8.0, old * new),
                (24.0, old),
                (40.0, old),
            ];
            for (middle, expected) in expected {
                // A quarter of the picture has one color in the middle, and others begin at its edges.
                let from_middle = if middle == -8.0 { 0.4 } else { 1.0 };
                let place = wall.point(Vec3::new(0.0, up * from_middle, middle + right * from_middle));
                let ours = color_at(&images[0], place);
                assert!(ours.abs_diff_eq(expected, 0.012), "{middle}, {quarter}: {ours} instead of {expected}");
                let pixel = pixel_of(place);
                // How solid things are, what they reflect, their own light and how they move.
                assert!((0..4).all(|image| image == 1 || images[image][pixel][3] == before[image][pixel][3]));
                assert!([4, 5].iter().all(|&image| images[image][pixel] == before[image][pixel]));
                // The original multiplies these too if a mark darkens the color: the first would be black, the surface would
                // face elsewhere, and it would hardly shine.
                assert_eq!(images[2][pixel], before[2][pixel]);
                // The texture is flat, so the surface still faces the same way.
                let normal = |image: &[[u8; 4]]| {
                    let [a, b, c, d] = image[pixel];
                    Vec2::new(u16::from_le_bytes([a, b]).into(), u16::from_le_bytes([c, d]).into()) / 65535.0
                };
                assert!(normal(&images[1]).distance(normal(&before[1])) < 0.01, "{middle}, {quarter}");
                let shine = Vec2::new(images[3][pixel][0].into(), images[3][pixel][1].into());
                let [bare, full] =
                    [&before[3][pixel], &[180, 90, 0, 0]].map(|[x, y, ..]| Vec2::new((*x).into(), (*y).into()));
                let expected = match middle {
                    -24.0 => bare.lerp(full, alpha * 0.5),
                    -8.0 | 8.0 => bare.lerp(full, alpha),
                    _ => bare,
                };
                assert!(shine.distance(expected) < 2.5, "{middle}, {quarter}: {shine} instead of {expected}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn later_marks_are_over_earlier_ones() {
    in_studio(|studio| {
        let wall = Transform { translation: CAMERA + Vec3::X * 100.0, ..Transform::IDENTITY };
        let solids = [Solid { mesh: studio.square(70.0, 70.0), color: OTHER_COLOR, place: wall, bones: Vec::new() }];
        let textures = [0, 1].map(|color| studio.textures([COLORS[color]; 4], 255));
        let textures = textures.each_ref().map(|all| all.each_ref().map(|(slot, texture)| (*slot, texture)));
        let [red, green] = textures.each_ref().map(|textures| Material { look: Look::default(), textures });
        let at = |material, right: f32| mark(material, wall.translation + Vec3::Z * right, Vec3::splat(20.0));
        // The first shader works on 64 at once. These are in a row above the others, and the last one is below it.
        let row = (0..69).map(|number| {
            let place = wall.translation + Vec3::new(0.0, 35.0, number as f32 - 34.0);
            Mark { place, ..at(&green, 0.0) }
        });
        // The middle of the last of these is outside the picture.
        let few = [at(&red, -24.0), at(&green, -20.0), at(&red, 0.0), at(&red, 2.0), at(&green, -2.0), at(&red, 55.0)];
        let marks: Vec<_> = few.into_iter().chain(row).chain([at(&green, 30.0)]).collect();
        let images = studio.draw(&studio.frame, &solids, &marks);
        for (right, color) in [(-32.0, 0), (-22.0, 1), (-3.0, 1), (10.0, 0), (30.0, 1), (47.0, 0)] {
            let ours = color_at(&images[0], wall.translation + Vec3::Z * right);
            let expected = linear(COLORS[color]);
            assert!(ours.abs_diff_eq(expected, 0.01), "{right}: {ours} instead of {expected}");
        }
    });
}

/// A thing with a mark goes from one place to another. Behind it is a wall whose own mark reaches through the thing, and
/// so does that of the thing through the wall. Somebody with bones stands before both.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn marks_stay_on_what_moves() {
    /// Half the size of the thing in its own space, and the sizes of the marks.
    const HALF: f32 = 10.0;
    const ON_THING: Vec3 = Vec3::new(9.0, 40.0, 40.0);
    /// How far to the right of the middle of the thing its mark is, in the space of the thing.
    const MARK_AT: f32 = 5.0;
    const ON_WALL: Vec3 = Vec3::new(64.0, 60.0, 60.0);
    const THING: [u8; 3] = [90, 90, 90];
    const BODY: [u8; 3] = [240, 240, 240];
    in_studio(|studio| {
        let textures = [0, 1].map(|color| studio.textures([COLORS[color]; 4], 255));
        let textures = textures.each_ref().map(|all| all.each_ref().map(|(slot, texture)| (*slot, texture)));
        let [red, green] = textures.each_ref().map(|textures| Material { look: Look::default(), textures });
        let wall = Transform { translation: CAMERA + Vec3::X * 100.0, ..Transform::IDENTITY };
        let bone = Transform { translation: CAMERA + Vec3::new(80.0, 0.0, 4.0), ..Transform::IDENTITY };
        let places = [
            Transform { translation: CAMERA + Vec3::new(92.0, 4.0, -10.0), ..Transform::IDENTITY },
            Transform {
                rotation: Mat3::from_rotation_x(0.7) * Mat3::from_rotation_y(0.3),
                translation: CAMERA + Vec3::new(88.0, -8.0, -6.0),
                scale: 1.5,
            },
        ];
        for thing in places {
            let solid = |mesh, color, place| Solid { mesh, color, place, bones: Vec::new() };
            let body = Mesh::new(studio.device, &with_bones(facing_camera(5.0, 20.0), [1, 1]));
            let body = Solid { bones: vec![Transform::IDENTITY, bone], ..solid(body, BODY, Transform::IDENTITY) };
            let solids = [
                solid(studio.square(70.0, 70.0), OTHER_COLOR, wall),
                body,
                // After what hides a part of it.
                solid(studio.square(HALF, HALF), THING, thing),
            ];
            let marks = [
                mark(&red, wall.translation, ON_WALL),
                Mark { on: Some(1), ..mark(&green, Vec3::new(0.0, 0.0, MARK_AT), ON_THING) },
                // On something that is not there.
                Mark { on: Some(9), ..mark(&green, Vec3::ZERO, ON_WALL) },
            ];
            let images = studio.draw(&studio.frame, &solids, &marks);
            let mut seen = [0; 5];
            for (pixel, &[r, g, b, _]) in images[0].iter().enumerate() {
                let [x, y] = [pixel % SIZE, pixel / SIZE].map(|part| (part as f32 + 0.5) / SIZE as f32 - 0.5);
                let way = Vec3::new(1.0, -y, x);
                // Where one looks at the plane of something, in its own space, and whether that is close to an edge.
                let hit = |place: &Transform| {
                    let back = place.inverse();
                    let (start, way) = (back.point(CAMERA), back.point(CAMERA + way) - back.point(CAMERA));
                    start - way * (start.x / way.x)
                };
                let inside = |hit: Vec3, right: f32, half: [f32; 2]| {
                    let over = ((hit.z - right).abs() - half[0]).max(hit.y.abs() - half[1]);
                    (over.abs() > 1.5).then_some(over < 0.0)
                };
                let on_thing = hit(&thing);
                let half = ON_THING / 2.0 / thing.scale;
                let (kind, color) = match (
                    inside(hit(&bone), 0.0, [5.0, 20.0]),
                    inside(on_thing, 0.0, [HALF; 2]),
                    inside(on_thing, MARK_AT, [half.x, half.y]),
                    inside(hit(&wall), 0.0, [ON_WALL.x / 2.0, ON_WALL.y / 2.0]),
                ) {
                    (Some(true), ..) => (0, BODY),
                    (Some(false), Some(true), Some(true), _) => (1, COLORS[1]),
                    (Some(false), Some(true), Some(false), _) => (2, THING),
                    (Some(false), Some(false), _, Some(true)) => (3, COLORS[0]),
                    (Some(false), Some(false), _, Some(false)) => (4, OTHER_COLOR),
                    _ => continue,
                };
                seen[kind] += 1;
                let (ours, expected) = (linear([r, g, b]), linear(color));
                assert!(ours.abs_diff_eq(expected, 0.01), "{pixel}, {kind}: {ours} instead of {expected}");
            }
            assert!(seen.iter().all(|&count| count > 10), "{seen:?}");
        }
    });
}

/// Deep marks look the same as others where they have their full height. Seen from the side, what is deep moves.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn deep_marks_have_their_shaders() {
    in_studio(|studio| {
        let rotation = Mat3::from_rotation_y(0.9);
        let wall = Transform { rotation, translation: CAMERA + Vec3::X * 100.0, scale: 1.0 };
        let solids = [Solid { mesh: studio.square(70.0, 70.0), color: OTHER_COLOR, place: wall, bones: Vec::new() }];
        let high = studio.textures(COLORS, 255);
        let mut deep = studio.textures(COLORS, 255);
        deep[2].1 = studio.view_of([[0, 0, 0, 255]; 4], false);
        let wet = Frame { wetness: 0.5, ..studio.frame };
        let shown = |frame: &Frame, textures: &[(Slot, TextureView); 4], relief| {
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = Material { look: Look { relief, multiplies: false }, textures };
            let mark = Mark {
                rotation: wall.rotation * onto_square(),
                light: Vec3::X,
                ..mark(&material, wall.translation, Vec3::splat(40.0))
            };
            let [color, ..] = studio.draw(frame, &solids, &[mark]);
            color
        };
        for frame in [&studio.frame, &wet] {
            let flat = shown(frame, &high, None);
            for has_shadows in [false, true] {
                let relief = Some(Relief { scale: 2.0, steps: 40, has_shadows });
                let close = |a: &[[u8; 4]], b: &[[u8; 4]]| {
                    a.iter().zip(b).filter(|(a, b)| a.iter().zip(*b).all(|(a, b)| a.abs_diff(*b) < 4)).count()
                };
                let same = close(&shown(frame, &high, relief), &flat);
                let moved = close(&shown(frame, &deep, relief), &flat);
                assert!(same > SIZE * SIZE * 99 / 100, "{has_shadows}: {same}");
                assert!(moved < SIZE * SIZE * 97 / 100, "{has_shadows}: {moved}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn marks_on_skin_go_along_with_bones() {
    in_studio(|studio| {
        let shape = with_bones(facing_camera(20.0, 20.0), [1, 0]);
        // All corners of the mark go with one bone, and half of the lower ones with the other.
        let bones = [Vec3::new(100.0, 6.0, 8.0), Vec3::new(100.0, -10.0, 4.0)]
            .map(|by| Transform { translation: CAMERA + by, ..Transform::IDENTITY });
        let place = Transform::IDENTITY;
        let body = Solid { mesh: Mesh::new(studio.device, &shape), color: OTHER_COLOR, place, bones: bones.to_vec() };
        // The upper left half of the square shows the picture, and some of it is beyond the edge.
        let corners = [(0, Vec2::ZERO), (2, Vec2::new(0.0, 1.25)), (1, Vec2::new(1.25, 0.0))];
        let mark = skin_mesh(studio.device, &shape, &corners, &[[0, 1, 2]]).unwrap();
        assert!(skin_mesh(studio.device, &shape, &corners, &[[0, 1, 3]]).is_none());

        let mut pass = GeometryPass::new(studio.device, studio.queue, studio.groups, &studio.frame_buffer).unwrap();
        let mut effects = EffectPass::new(studio.device, studio.groups, &studio.frame_buffer).unwrap();
        let object = studio.object(&mut pass, &body);
        let targets = Targets::new(studio.device, SIZE as u32, SIZE as u32);
        let blood = [150, 20, 30];
        let picture = studio.view_of([[150, 20, 30, ALPHA]; 4], true);
        let look = skin_look(shape.geometry.layout, 0.75);
        let material = effect_pass::Material {
            look: &look,
            textures: &[(effect_pass::Slot::Base, &picture)],
            tiling: TILING,
            two_sided: false,
        };
        let lights = lights_of(NIGHT, Vec::new());
        let prepared = effects.prepare(&mark, &material, body.pose(), (&studio.view, &lights), &targets.depth).unwrap();
        let Prepared::OnSurface(mark) = prepared else { panic!("not on a surface") };
        let mut commands = studio.device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &studio.view, &[mark, object]);
        let [color, ..] = pixels(studio.device, studio.queue, commands, targets.images.each_ref());

        let old = linear(OTHER_COLOR);
        let darker = old * Vec3::ONE.lerp(linear(blood), 0.75 * f32::from(ALPHA) / 255.0);
        // The upper corners follow the second bone, and the lower ones are between the two.
        let middle = |up: f32| bones[1].translation.lerp(bones[0].translation, 0.5 * (0.5 - up / 40.0));
        for (right, up, expected) in
            [(-14.0, 14.0, darker), (-14.0, -4.0, darker), (4.0, 14.0, darker), (14.0, -14.0, old)]
        {
            let ours = color_at(&color, middle(up) + Vec3::new(0.0, up, right));
            assert!(ours.abs_diff_eq(expected, 0.012), "{right}, {up}: {ours} instead of {expected}");
        }
    });
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn glows_are_over_what_they_are_on() {
    const FALLOFF: f32 = 2.0;
    in_studio(|studio| {
        let mut pass = GeometryPass::new(studio.device, studio.queue, studio.groups, &studio.frame_buffer).unwrap();
        let mut light = LightPass::new(studio.device, studio.groups, &studio.frame_buffer).unwrap();
        let mut glows = GlowPass::new(studio.device, studio.groups, &studio.frame_buffer).unwrap();
        let rotation = Mat3::from_rotation_z(0.9);
        let at = |right: f32| Transform {
            rotation,
            translation: CAMERA + Vec3::new(100.0, 0.0, right),
            ..Transform::IDENTITY
        };
        let strips = [-36.0, -12.0, 12.0, 36.0].map(|right| Solid {
            mesh: studio.square(6.0, 20.0),
            color: OTHER_COLOR,
            place: at(right),
            bones: Vec::new(),
        });
        let base = glow::Look {
            kind: Kind::empty(),
            blend: glow::blend(5, 2),
            fill: Vec4::new(0.9, 0.4, 0.2, 0.6),
            fill_scale: 1.5,
            edge: Vec4::new(0.2, 0.5, 0.9, 0.7),
            edge_falloff: FALLOFF,
            uv_offset: Vec2::ZERO,
            uv_scale: Vec2::ONE,
            hole_size: None,
        };
        assert_eq!(base.blend, Some(Blend { source: 6, destination: 0 }));
        let mixed = glow::Look { blend: glow::blend(5, 6), kind: Kind::HAS_ALPHA, ..base };
        // Holes are where the texture, which has 100, is more solid than this.
        let looks =
            [base, mixed, glow::Look { hole_size: Some(98), ..base }, glow::Look { hole_size: Some(100), ..base }];
        let surface = glow::Surface {
            features: Features::empty(),
            alpha_threshold: None,
            body: f4_core::maths::Sphere { center: CAMERA, radius: 1.0 },
        };
        let texel = [150, 220, 190, 100];
        let fill = studio.view_of([texel; 4], false);
        let layers: Vec<_> = strips
            .iter()
            .zip(looks)
            .map(|(strip, look)| {
                let material = glow::Material { look, surface, textures: &[(glow::Slot::Fill, &fill)] };
                glows.prepare(&strip.mesh, &material, strip.pose(), &studio.view).unwrap()
            })
            .collect();
        assert_eq!(layers.iter().map(|layer| layer.is_see_through()).collect::<Vec<_>>(), [false, true, false, false]);

        let objects: Vec<_> = strips.iter().map(|strip| studio.object(&mut pass, strip)).collect();
        let targets = Targets::new(studio.device, SIZE as u32, SIZE as u32);
        let images = LightTargets::new(studio.device, SIZE as u32, SIZE as u32);
        let lights = lights_of(NIGHT, Vec::new());
        let mut commands = studio.device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &studio.view, &objects);
        light.draw(&mut commands, &targets, &images, &studio.view, &lights, &[]).unwrap();
        draw_layers(&mut commands, &images.image, &targets.depth, &layers);
        let [image] = pixels(studio.device, studio.queue, commands, [&images.image]);

        let [red, green, blue, alpha] = texel.map(|part| f32::from(part) / 255.0);
        for (strip, (look, is_there)) in strips.iter().zip([(base, true), (mixed, true), (base, false), (base, true)]) {
            let place = strip.place.translation;
            let to_eye = (CAMERA - place).normalize();
            let edge = (1.0 - (rotation * -Vec3::X).dot(to_eye)).powf(FALLOFF);
            let linear = |color: Vec4| color.truncate().powf(2.2);
            let fill = linear(look.fill) * look.fill_scale * Vec3::new(red, green, blue);
            let solid = look.fill.w * look.fill_scale * alpha + edge * look.edge.w;
            // Nothing else has light here, so what is behind it is black.
            let color = (fill + linear(look.edge) * edge * edge * look.edge.w) * solid;
            let expected = if is_there { color } else { Vec3::ZERO };
            let ours = from_small(image[pixel_of(place)]);
            assert!((ours - expected).abs().cmple(expected / 30.0 + 0.004).all(), "{ours} instead of {expected}");
        }
    });
}
