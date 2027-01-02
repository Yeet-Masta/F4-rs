//! How marks on skin look: the game makes one on a real body.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_core::maths::Transform;
use f4_formats::{
    material::Blend,
    nif::{
        Block, Nif,
        shape::{SegmentedTriShape, VertexLayout},
    },
};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    scenes::SceneObject,
    shading::Memory,
};
use f4_render::{Features, effect_pass::Technique, mark_pass::skin};
use glam::{Mat3, Vec3, Vec4};

/// What the game would get from the graphics card: a `TriShapeDataAccess` of seven addresses.
static MESH: Mutex<[usize; 7]> = Mutex::new([0; 7]);

/// Stands for `GetTriShapeDataAccess`.
unsafe extern "win64" fn mesh_data(_: usize, _: bool) -> *mut [usize; 7] {
    &raw mut *MESH.lock().unwrap()
}
unsafe extern "win64" fn nothing() -> usize {
    0
}
/// Stands for what makes buffers on the graphics card.
unsafe extern "win64" fn buffer() -> usize {
    Box::leak(Memory::new()).address()
}
/// Stands for `NiAlignedMalloc`, for places of bones. They are not freed.
unsafe extern "win64" fn allocate(size: usize, _: usize) -> *mut u128 {
    Box::leak(vec![0u128; size.div_ceil(16).max(1)].into_boxed_slice()).as_mut_ptr()
}
/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known.
unsafe extern "win64" fn copy_material(property: *mut usize, material: *const [usize; 0x18], _: bool) {
    const MATERIAL: usize = 0x58 / 8;
    // SAFETY: the game only has materials of effects here, which are not larger, or none.
    unsafe {
        if !material.is_null() {
            *property.add(MATERIAL) = ptr::from_ref(Box::leak(Box::new(*material))) as usize;
        }
    }
}
/// Stands for `BSTextureDB::Request`, which finds no textures but says that they are there.
unsafe extern "win64" fn has_texture() -> u32 {
    0
}
/// Stands for `BGSTextureSet::GetTexturePath`.
unsafe extern "win64" fn texture_path(_: usize, _: u32) -> *const i8 {
    c"a".as_ptr()
}

fn is_needed(class: &str) -> bool {
    ["NiNode", "BSTriShape", "BSSubIndexTriShape", "BSSkin::Instance", "BSSkin::BoneData"].contains(&class)
}

/// The address of an object of a scene, which is in the list of its parent.
fn address_of(object: SceneObject<'_>) -> usize {
    const SIZE: usize = 0x160 / 8;
    // SAFETY: all objects of a scene have the address of their parent, and that has a list of its children.
    unsafe {
        let parent: usize = object.get(0x28);
        let (children, count) = ((parent + 0x128) as *const *const usize, (parent + 0x132) as *const u16);
        let children = (0..usize::from(*count)).map(|index| *(*children).add(index));
        let start: [usize; SIZE] = object.get(0);
        children.filter(|&child| child != 0).find(|&child| *(child as *const [usize; SIZE]) == start).unwrap()
    }
}

/// The shape of a mark that the game puts into the middle of `ours`, a shape of a body in `mesh`.
fn marked_shape(game: &Game, contents: Vec<u8>, mesh: &Nif, ours: &SegmentedTriShape) -> Option<usize> {
    game.load_scene(contents.clone(), |class| class == "NiNode");
    // SAFETY: the signatures of `BSSkin::RegisterLoaders` and `NiStream::RegisterLoader`, and the address of what makes an
    // object of the class.
    unsafe {
        game.function::<unsafe extern "win64" fn()>(0x1_41bb_3e50)();
        let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
        register(c"BSSubIndexTriShape".as_ptr(), 0x1_41cd_4e50);
    }
    let root = game.load_scene(contents, is_needed);
    root.update(None);
    let objects = root.all();
    let name = &ours.shape.geometry.placed.object.name;
    let is_ours = |object: &&SceneObject<'_>| object.is("BSSubIndexTriShape") && *object.name() == name[..];
    let shape = address_of(*objects.iter().find(is_ours)?);
    assert!(mesh.get(ours.shape.geometry.skin).is_some());
    *MESH.lock().unwrap() =
        [0, 0, 0, 0, 0, ours.shape.vertices.as_ptr() as usize, ours.shape.triangles.as_ptr() as usize];
    let mut corners = vec![Vec4::ZERO; ours.shape.vertex_count.into()];
    let mut normals = corners.clone();
    // SAFETY: the signature of `ApplySkinningToGeometry`, and where a shape has its place.
    let origin = unsafe {
        type Bend = unsafe extern "win64" fn(usize, *mut Vec4, *mut Vec4, *mut [usize; 7]);
        let mesh = &raw mut *MESH.lock().unwrap();
        game.function::<Bend>(0x1_41d2_a9d0)(shape, corners.as_mut_ptr(), normals.as_mut_ptr(), mesh);
        *((shape + 0xa0) as *const Vec3)
    };
    let triangle = ours.shape.triangles[ours.shape.triangles.len() / 2];
    let [a, b, c] = triangle.map(|corner| corners[usize::from(corner)].truncate() + origin);
    let into = -(b - a).cross(c - a).normalize();

    let mut functions = Box::new([0usize; 64]);
    functions[0x148 / 8] = texture_path as *const () as usize;
    let [mut data, mut textures] = [(); 2].map(|()| Memory::new());
    textures.set(0x68, functions.as_ptr());
    let side = into.any_orthonormal_vector();
    // The game lays the picture on with the rotation the wrong way around.
    let rotation = Mat3::from_cols(side, into.cross(side), into).transpose();
    let effect: &mut Memory = Box::leak(Memory::new());
    // SAFETY: the signatures of the constructors of the two objects, and of `DecalProjection`.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize)>(0x1_4018_5a20)(data.address());
        data.set_transform(0, &Transform { rotation, translation: a, scale: 0.0 });
        data.set(0x40, into);
        data.set(0x8c, [40.0_f32; 3]);
        data.set(0x78, textures.address());
        data.set(0xcc, 0xff_u8);
        let create: unsafe extern "win64" fn(*const Memory, usize, f32, usize) = game.function(0x1_4073_0720);
        create(effect, data.address(), 30.0, shape);
        effect.set(0xc4, 0.0f32);
        game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_4073_0de0)(effect);
    }
    Some(effect.get::<usize>(0x40)).filter(|&made| made != 0)
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn marks_on_skin_look_as_in_the_game() {
    const BODY: &str = "meshes\\actors\\character\\characterassets\\malebody.nif";
    let mut game = game();
    let functions: [(usize, *const c_void); 9] = [
        (0x1_41d2_c2a0, mesh_data as _),
        (0x1_41d0_dec0, nothing as _),
        (0x1_41d0_d530, buffer as _),
        (0x1_41d0_be10, buffer as _),
        (0x1_41d0_d8a0, nothing as _),
        (0x1_41b3_d720, allocate as _),
        (0x1_41b3_d950, nothing as _),
        (0x1_41c9_6040, has_texture as _),
        // `LoadSSFMetadata`: the files that say which bone a segment belongs to.
        (0x1_41d2_a2f0, nothing as _),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are the same, or arguments and results are not used.
        unsafe { game.replace(address, function) };
    }
    let contents = archives().into_iter().find_map(|(_, archive)| {
        let entry = archive.entries().iter().find(|entry| path_of(entry).eq_ignore_ascii_case(BODY))?;
        Some(archive.read(entry).unwrap())
    });
    let contents = contents.expect("no body");
    let mesh = Nif::read(&contents).unwrap();
    let shape = mesh.blocks.iter().find_map(|block| match block {
        Block::BSSubIndexTriShape(shape) => Some(shape),
        _ => None,
    });
    let ours = shape.expect("no shape with bones");
    // SAFETY: the stand-in has the signature of `BSShaderProperty::SetMaterial`.
    let made = unsafe {
        game.with_replaced(0x1_427b_c560, copy_material as *const c_void, |game| {
            marked_shape(game, contents.clone(), &mesh, ours).expect("there is no mark")
        })
    };
    let layout = ours.shape.geometry.layout;
    let look = skin::look(layout, 0.6);
    // SAFETY: these are the fields of a `BSGeometry`, its `NiAlphaProperty` and its `BSEffectShaderProperty` with the
    // material of that.
    unsafe {
        let at = |address: usize, offset: usize| (address + offset) as *const usize;
        let (alpha, property) = (*at(made, 0x130), *at(made, 0x138));
        let material = *at(property, 0x58);
        assert_eq!(*at(made, 0x150).cast::<VertexLayout>(), layout);
        let flags = *at(alpha, 0x28).cast::<u16>();
        let factors = Blend { source: u32::from(flags >> 1 & 15), destination: u32::from(flags >> 5 & 15) };
        assert_eq!(((flags & 1 != 0).then_some(factors), flags >> 9 & 1), (look.blend, 0));
        let features = Features::from_bits_retain(*at(property, 0x30).cast());
        // The game notes here that it has moved, which nothing of ours reads.
        assert_eq!(features - Features::TRANSFORM_CHANGED, look.features);
        let number = |offset: usize| *at(material, offset).cast::<f32>();
        assert_eq!([0x48, 0x4c, 0x50, 0x54].map(number), look.color.extend(look.alpha).to_array());
        assert_eq!(
            [number(0x84), number(0x80), number(0xb0)],
            [look.color_scale, look.soft_depth, look.environment_scale]
        );
        assert_eq!([0x0c, 0x10, 0x1c, 0x20].map(number), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(*at(material, 0xb5).cast::<u8>(), look.lighting_influence);
        // Nothing is past the edges of the picture.
        assert_eq!(*at(material, 0xb4).cast::<u8>(), 0);
        assert_eq!((skin::TILING.u, skin::TILING.v), (false, false));
    }
    let technique = Technique::new(&look);
    assert!(technique.contains(Technique::DECAL | Technique::SKINNED | Technique::MULTIPLIED | Technique::TEXTURE));
}
