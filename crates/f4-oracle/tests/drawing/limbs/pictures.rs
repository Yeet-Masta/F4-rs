//! What limbs look like that were cut.

use std::{ops::Range, sync::Mutex};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::{
    material::{Surface, Tiling},
    nif::shape::{TriShape, VertexPart},
    shader::read_shaders,
};
use f4_render::{
    Features, FrameBuffer, View,
    geometry_pass::{GeometryPass, Material, Object, Slot, Targets, Technique},
    limb_cut::{Blade, Cutter, End, EndMesh, Ends, Flesh, Side, Wound},
    mesh::{Mesh, Pose},
    surface::Look,
};
use glam::{Mat3, Quat, Vec3};
use half::f16;
use wgpu::{CommandEncoderDescriptor, Device, Queue, TextureView};

use super::{
    super::{SIZE, frame_of, pixels, processor, shaders, texture_with_holes},
    Shape, Worn,
    divided::places,
    each_worn,
};

const WHITE: [u8; 4] = [255; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
/// Torn skin that one can see through.
const HALF_GREEN: [u8; 4] = [0, 255, 0, 160];
/// A surface that faces where its triangle does.
const FLAT: [u8; 4] = [128, 128, 255, 255];

/// Textures of one color each.
struct Colors {
    surface: [TextureView; 3],
    flesh: [TextureView; 3],
    cuff: [TextureView; 3],
    /// Flesh that stays in the plane, and that stands out as far as it can.
    heights: [TextureView; 2],
}

/// Draws shapes into small pictures.
struct Painter<'a> {
    device: Device,
    queue: Queue,
    frame: FrameBuffer,
    pass: GeometryPass<'a>,
    ends: Ends<'a>,
    cutter: Cutter,
    colors: Colors,
}

/// What to draw of a shape that was cut.
struct Scene<'s> {
    /// Triangles with the corners of the shape.
    meshes: Vec<Mesh>,
    ends: Vec<&'s EndMesh>,
    /// Which of the two heights the flesh has, and whether there is torn skin.
    height: usize,
    has_cuff: bool,
}

/// A bone with its cut in the world.
struct Place<'p> {
    wound: &'p Wound,
    bones: &'p [Transform],
}

impl Painter<'_> {
    /// The colors and then the directions of the surface in a picture.
    fn draw(&mut self, view: &View, scene: &Scene<'_>, place: &Place<'_>) -> [Vec<[u8; 4]>; 2] {
        let Self { device, queue, frame, pass, ends, colors, .. } = self;
        let look = Look::new(Features::SKINNED, &Surface::read(b"{}").unwrap());
        let [color, normal, shine] = &colors.surface;
        let material = Material {
            technique: Technique::TEXTURE | Technique::NORMALS | Technique::TANGENTS | Technique::SKINNED,
            look: &look,
            textures: &[(Slot::Diffuse, color), (Slot::Normal, normal), (Slot::SmoothSpecular, shine)],
            tiling: Tiling { u: true, v: true },
            two_sided: false,
        };
        let height = &colors.heights[scene.height];
        let flesh = |textures| as_flesh(textures, height);
        let textures = [Some(flesh(&colors.flesh)), scene.has_cuff.then(|| flesh(&colors.cuff))];

        frame.set(queue, &frame_of(*view));
        let pose = Pose { place: &Transform::IDENTITY, bones: place.bones };
        let mut objects: Vec<Object<'_>> = Vec::new();
        for mesh in scene.meshes.iter().filter(|mesh| !mesh.is_empty()) {
            objects.push(pass.prepare(mesh, &material, [pose; 2]).unwrap());
        }
        for mesh in &scene.ends {
            objects.extend(ends.prepare(mesh, &material, textures, place.wound, view, [pose; 2]).unwrap());
        }
        let targets = Targets::new(device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, view, &objects);
        let [colors, directions] = pixels(device, queue, commands, [&targets.images[0], &targets.images[1]]);
        // These have two numbers with 16 bits, whose lower halves only tell how they were rounded.
        [colors, directions.into_iter().map(|[_, x, _, y]| [x, y, 0, 0]).collect()]
    }
}

fn as_flesh<'a>([color, normal, shine]: &'a [TextureView; 3], height: &'a TextureView) -> Flesh<'a> {
    Flesh { color, normal, shine, height }
}

/// A picture without perspective of what is this far around a place at most. `forward` is where the camera looks.
fn looking_at(place: Vec3, forward: Vec3, right: Vec3, radius: f32) -> View {
    let camera = Transform {
        rotation: Mat3::from_cols(forward, right.cross(forward), right),
        translation: place - forward * radius * 10.0,
        scale: 1.0,
    };
    let frustum = Frustum {
        left: -radius,
        right: radius,
        top: radius,
        bottom: -radius,
        near: 1.0,
        far: radius * 20.0,
        orthographic: true,
    };
    View::new(&camera, &frustum)
}

/// Somewhere far from the middle of the world, where small mistakes become large.
fn far_away(random: &mut Random) -> Transform {
    let turn = [(); 4].map(|()| random.between(-1.0, 1.0));
    Transform {
        rotation: Mat3::from_quat(Quat::from_array(turn).normalize()),
        translation: Vec3::from([(); 3].map(|()| random.between(2000.0, 8000.0))),
        scale: 1.0,
    }
}

/// How many pixels differ by more than a little.
fn different(ours: &[[u8; 4]], theirs: &[[u8; 4]]) -> usize {
    const NEAR: u8 = 24;
    let is_near = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < NEAR);
    ours.iter().zip(theirs).filter(|&(a, b)| !is_near((a, b))).count()
}

fn is_red(pixel: [u8; 4]) -> bool {
    pixel[0] > 128 && pixel[1] < 64
}

fn is_green(pixel: [u8; 4]) -> bool {
    pixel[1] > 128 && pixel[0] < 128
}

/// How much area the triangles enclose where a plane divides them, seen from outside the body. It is negative for linings,
/// whose triangles face inwards, and so does their flesh.
fn enclosed(shape: &Shape<'_>, parts: &[(Range<usize>, Side)], blade: &Blade, center: Vec3) -> f32 {
    let all = places(shape.triangles.geometry.layout, &shape.triangles.vertices);
    let distance = |place: Vec3| (place - blade.place).dot(blade.to_body);
    let divided = parts.iter().filter(|(_, side)| *side == Side::Divided);
    let triangles = divided.flat_map(|(range, _)| &shape.triangles.triangles[range.clone()]);
    let area = |triangle: &[u16; 3]| {
        let corners = triangle.map(|corner| all[usize::from(corner)]);
        // Where the way around the triangle leaves the body, and where it comes back.
        let crossing = |leaves: bool| {
            (0..3).map(|corner| [corners[corner], corners[(corner + 1) % 3]]).find_map(|[from, to]| {
                let (before, after) = (distance(from), distance(to));
                let is_it = (before > 0.0) == leaves && (after > 0.0) != leaves;
                is_it.then(|| from.lerp(to, before / (before - after)) - center)
            })
        };
        let (Some(out), Some(back)) = (crossing(true), crossing(false)) else { return 0.0 };
        back.cross(out).dot(-blade.to_body) / 2.0
    };
    triangles.map(area).sum()
}

/// The same triangles, but each corner is moved by four bones. That is rare where limbs are cut.
fn moved_by_four(old: &TriShape) -> TriShape {
    /// The fourth bone has the tenth that is left.
    const PARTS: [f32; 3] = [0.4, 0.3, 0.2];
    let mut new = old.clone();
    let layout = new.geometry.layout;
    let bones = layout.offset(VertexPart::Bones).unwrap();
    for corner in new.vertices.chunks_exact_mut(layout.size()) {
        let (numbers, _) = corner[bones..].as_chunks_mut();
        for (number, part) in numbers.iter_mut().zip(PARTS) {
            *number = f16::from_f32(part).to_le_bytes();
        }
    }
    new
}

/// Compares pictures of a shape that is cut at a bone, where each bone is up to `bent` units out of its place. Says
/// whether torn skin is seen, and through it.
fn check(painter: &mut Painter<'_>, shape: &Shape<'_>, bent: f32, random: &mut Random) -> Result<bool, String> {
    /// At edges and where the flesh of both ends meets the skin, rounding decides.
    const MOST_DIFFERENT: f32 = 0.03;
    let cuts = shape.all_cuts();
    let (segment, bone, number) = cuts[random.below(cuts.len() as u32) as usize];
    let offset = shape.as_cut().closest_cut(segment, bone, 5.0).unwrap();
    let blade = shape.blade(number, offset);
    let parts = shape.parts(segment, bone);
    let pieces = painter.cutter.cut(&shape.source(), &parts, &blade).map_err(|error| error.to_string())?;
    let Some(section) = pieces.section else { return Ok(false) };
    let is_lining = enclosed(shape, &parts, &blade, section.center) < 0.0;
    let depth = section.width / 4.0;
    let wound = Wound { bone: number, fitted: shape.fitted.bones[number].transform, blade, section, depth };
    let world = far_away(random);
    let bones = vec![world; shape.names.len()];
    let place = Place { wound: &wound, bones: &bones };
    let device = painter.device.clone();
    let whole = Mesh::new(&device, shape.triangles);
    let triangles = &shape.triangles.triangles;
    let gone = shape.shown.triangles(segment);
    let others = [&triangles[..gone.start], &triangles[gone.end..], &pieces.body].concat();
    let [body, limb] = [&others, &pieces.limb].map(|triangles| whole.with_triangles(&device, triangles));
    let [of_body, of_limb] = [End::Body, End::Limb].map(|end| EndMesh::new(&device, &pieces, end, 8.0));
    let (center, along) = (world.point(section.center), -(world.rotation * blade.to_body));
    let across = along.any_orthonormal_vector();

    // Put together again, it looks as before, also if each bone is a little out of its place.
    let mut moved = bones.clone();
    for bone in &mut moved {
        bone.translation += Vec3::from([(); 3].map(|()| random.between(-bent, bent)));
    }
    let bent = Place { wound: &wound, bones: &moved };
    let view = looking_at(center, across, along, section.width);
    let before = Scene { meshes: vec![whole], ends: Vec::new(), height: 0, has_cuff: false };
    let expected = painter.draw(&view, &before, &bent);
    let together =
        Scene { meshes: vec![body.clone(), limb.clone()], ends: vec![&of_body, &of_limb], height: 0, has_cuff: false };
    let ours = painter.draw(&view, &together, &bent);
    let count = expected[0].iter().filter(|pixel| **pixel != [0; 4]).count();
    for (what, ours, expected) in [("colors", &ours[0], &expected[0]), ("directions", &ours[1], &expected[1])] {
        let different = different(ours, expected);
        if different as f32 > count as f32 * MOST_DIFFERENT {
            return Err(format!("{segment} at {bone}, {offset}: {different} of {count} {what} differ"));
        }
    }

    // How far a pixel is out of the body, as the picture goes to the right.
    let center_out = (center - world.point(blade.place)).dot(along);
    let out = |column: usize| ((column as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0) * section.width + center_out;
    let pixel = section.width * 2.0 / SIZE as f32;
    // The chest can be in front of an arm, so there is nothing else here.
    let with_flesh = Scene { meshes: Vec::new(), ends: vec![&of_body], height: 1, has_cuff: true };
    let [colors, _] = painter.draw(&view, &with_flesh, &place);
    // 160 of 255 over black, in the steps that an image with sRGB has.
    let is_see_through = |[red, green, ..]: &&[u8; 4]| *red < 16 && green.abs_diff(207) < 3;
    let fades = colors.iter().filter(is_see_through).count() > 3;
    let farthest = |is_it: fn([u8; 4]) -> bool, sign: f32| {
        let found = colors.iter().enumerate().filter(|(_, color)| is_it(**color));
        found.map(|(index, _)| out(index % SIZE) * sign).fold(f32::MIN, f32::max)
    };
    let (flesh, skin) = (farthest(is_red, 1.0), farthest(is_green, -1.0));
    if flesh > depth + pixel * 2.0 || flesh < depth * 0.5 {
        return Err(format!("{segment} at {bone}, {offset}: flesh is {flesh} out and not {depth}"));
    }
    /// Torn skin ends here.
    const CUFF: f32 = 10.0;
    if skin > CUFF + pixel * 2.0 {
        return Err(format!("{segment} at {bone}, {offset}: skin is torn {skin} from the cut"));
    }

    // Both holes are closed. One sees the flesh of a lining from within, where the lining itself would be in front of it.
    for (end, mesh, forward) in [(&of_body, body, -along), (&of_limb, limb, along)] {
        let (meshes, forward) = if is_lining { (Vec::new(), -forward) } else { (vec![mesh], forward) };
        let view = looking_at(center, forward, across, section.width);
        let scene = Scene { meshes, ends: vec![end], height: 0, has_cuff: false };
        let [colors, _] = painter.draw(&view, &scene, &place);
        let red = colors.iter().filter(|color| is_red(**color)).count();
        if red == 0 {
            return Err(format!("{segment} at {bone}, {offset}: one sees no flesh"));
        }
    }
    Ok(skin > 0.0 && fades)
}

#[test]
#[ignore = "needs the game's files and llvmpipe"]
fn cut_limbs_are_closed_and_fit_together() {
    /// Every so many of the meshes.
    const STEP: usize = 12;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let plain = |color, has_colors| texture_with_holes(&device, &queue, [color; 4], has_colors);
    let set = |color| [plain(color, true), plain(FLAT, false), plain(WHITE, false)];
    let colors = Colors {
        surface: set(WHITE),
        flesh: set(RED),
        cuff: set(HALF_GREEN),
        heights: [plain([128; 4], false), plain(WHITE, false)],
    };
    let painter = Painter {
        pass: GeometryPass::new(&device, &queue, &groups, &frame).unwrap(),
        ends: Ends::new(&device, &groups, &frame).unwrap(),
        cutter: Cutter::new(&device, &queue, &groups).unwrap(),
        frame: frame.clone(),
        colors,
        device: device.clone(),
        queue: queue.clone(),
    };
    let painter = Mutex::new((painter, [0_usize; 2]));
    each_worn(|worn: &Worn, _| {
        let mut random = worn.random();
        if random.below(STEP as u32) != 0 {
            return Ok(());
        }
        for shape in worn.shapes().iter().filter(|shape| !shape.all_cuts().is_empty()) {
            let (painter, [all, torn]) = &mut *painter.lock().unwrap_or_else(|error| error.into_inner());
            let is_torn = check(painter, shape, 1.0, &mut random)?;
            let triangles = &moved_by_four(shape.triangles);
            check(painter, &Shape { triangles, ..shape.clone() }, 0.0, &mut random)
                .map_err(|error| format!("with four bones, {error}"))?;
            *all += 1;
            *torn += usize::from(is_torn);
        }
        Ok(())
    });
    let (_, [all, torn]) = painter.into_inner().unwrap();
    println!("{all} shapes, {torn} with torn skin");
    assert!(all > 20 && torn > 10, "only {all} shapes, {torn} with torn skin");
}
