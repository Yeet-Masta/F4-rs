//! What the shader that cuts is told, compared with the game.

use std::{
    collections::{BTreeSet, HashMap},
    ffi::{CString, c_void},
    sync::{
        LazyLock, Mutex, Once,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::body::SegmentBones;
use f4_oracle::{
    game::{Game, game},
    scenes::SceneObject,
    shading::{Memory, is_close, nothing},
};
use f4_render::limb_cut::{Blade, told};
use f4_scene::limbs::cut;
use glam::{Mat3, Quat, Vec3, Vec4};

use super::{Shape, Worn, each_worn};

/// What the game told its shader, for each shape that it cut.
static TOLD: Mutex<Vec<[u32; 84]>> = Mutex::new(Vec::new());
/// Where the bones of the skeleton at rest are.
static REST: Mutex<Option<HashMap<Name, Transform>>> = Mutex::new(None);

/// Stands for `BSGraphics::Renderer::SetComputeConstants`.
unsafe extern "win64" fn keep_told(_: usize, numbers: *const [u32; 84], bytes: u32) {
    assert_eq!(bytes as usize, size_of::<[u32; 84]>());
    // SAFETY: the game passes as many bytes.
    TOLD.lock().unwrap().push(unsafe { numbers.read_unaligned() });
}

/// Stands for `BSDismember::GetReferencePoseForBone`, which would load the skeleton of an actor.
unsafe extern "win64" fn rest_of(_: usize, name: *const usize, place: *mut [Vec4; 4]) -> bool {
    // SAFETY: a name is the address of an entry, whose text starts after these bytes.
    let name = unsafe { f4_oracle::game::text((name.read() + 0x18) as *const u8) };
    let Some(Transform { rotation, translation, scale }) =
        REST.lock().unwrap().as_ref().and_then(|rest| rest.get(&Name::new(&name)).copied())
    else {
        return false;
    };
    let axes = [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|axis| axis.extend(0.0));
    // SAFETY: the game has room for a `NiTransform` there.
    unsafe { place.write([axes[0], axes[1], axes[2], translation.extend(scale)]) };
    true
}

/// Stands for the functions of `BSGraphics::Renderer` that make buffers. All are the same one, which is empty.
extern "win64" fn empty_buffer() -> usize {
    static BUFFER: LazyLock<Box<Memory>> = LazyLock::new(Memory::new);
    BUFFER.address()
}

/// The game, without what needs the graphics card.
fn ready() {
    /// `BSGeometrySegmentSharedData::LoadSSF`, and then functions of `BSGraphics::Renderer` that set and clear
    /// buffers, and the one that chooses a heap.
    const LEFT_OUT: [usize; 18] = [
        0x1_41b9_b9d0,
        0x1_41d0_b390,
        0x1_41d0_b3b0,
        0x1_41d0_d940,
        0x1_41d0_d980,
        0x1_41d0_db90,
        0x1_41d0_dbb0,
        0x1_41d0_dbd0,
        0x1_41d0_dc20,
        0x1_41d0_dc60,
        0x1_41d0_dca0,
        0x1_41d0_dcc0,
        0x1_41d0_dce0,
        0x1_41d0_e0a0,
        0x1_41d0_e160,
        0x1_41d0_e370,
        0x1_41d1_0f70,
        0x1_41d1_bff0,
    ];
    const MAKE_BUFFERS: [usize; 3] = [0x1_41d0_d530, 0x1_41d0_d8c0, 0x1_41d0_e040];
    let mut game = game();
    for address in MAKE_BUFFERS {
        // SAFETY: ours reads no arguments, and the result is a buffer as with the others.
        unsafe { game.replace(address, empty_buffer as *const c_void) };
    }
    for address in LEFT_OUT {
        // SAFETY: nobody uses a result, and ours reads no arguments.
        unsafe { game.replace(address, nothing as *const c_void) };
    }
    // SAFETY: the signatures of those that they stand for.
    unsafe {
        game.replace(0x1_41d1_1a40, keep_told as *const c_void);
        game.replace(0x1_4029_9250, rest_of as *const c_void);
    }
}

/// The game's entry for a name.
fn name_in_game(game: &Game, name: &str) -> usize {
    let name = CString::new(name).unwrap();
    let mut entry = 0;
    // SAFETY: the signature of the constructor of `BSFixedString`, which is one pointer.
    unsafe {
        game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x1_41b4_1d40)(&mut entry, name.as_ptr());
    };
    entry
}

/// Loads a mesh with its skins, and gives the scene with its shapes that have segments and a skin.
fn load<'a>(game: &'a Game, worn: &Worn) -> (SceneObject<'a>, Vec<SceneObject<'a>>) {
    let is_needed = |class: &str| ["NiNode", "BSSubIndexTriShape", "BSSkin"].iter().any(|part| class.contains(part));
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        // Loading anything makes the list of classes.
        game.load_scene(worn.file.clone(), |class| class == "NiNode");
        // SAFETY: `NiStream::RegisterLoader` with the function that makes a `BSSubIndexTriShape`, and the one that
        // registers skins, as the game does when it starts.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            register(c"BSSubIndexTriShape".as_ptr(), 0x1_41cd_4e50);
            game.function::<unsafe extern "win64" fn()>(0x1_41bb_3e50)();
        }
    });
    let scene = game.load_scene(worn.file.clone(), is_needed);
    (scene, scene.all().into_iter().filter(|object| object.is("BSSubIndexTriShape")).collect())
}

/// Tells the game the bones of the parts of a shape.
fn set_bones(game: &Game, theirs: SceneObject<'_>, bones: &SegmentBones) {
    type Set = unsafe extern "win64" fn(usize, u32, &usize);
    // SAFETY: shapes with segments have their data here, which has what they share, and that the bones and their usual
    // one. The signature is that of `BSGeometrySegmentFlagData::SetSegmentBoneName`.
    unsafe {
        let shared = theirs.at(0x170).at(0x10);
        shared.set(0x58, name_in_game(game, &bones.base));
        for (&part, bone) in &bones.others {
            game.function::<Set>(0x1_41b9_a670)(shared.address() + 0x28, part, &name_in_game(game, bone));
        }
    }
}

/// Lets the game cut all shapes of a scene at once, and gives what it tells its shader.
fn told_in_game(
    game: &Game,
    scene: SceneObject<'_>,
    (segment, bone, wanted): (usize, Name, f32),
    rest: &Transform,
) -> Vec<[u32; 84]> {
    /// The object with the shader that cuts.
    const SHADER: usize = 0x1_4672_3140;
    /// How large a `BGSDismembermentManager` is.
    const MANAGER: usize = 0x8480;
    let functions = [nothing as *const c_void; 32];
    let mut shader = Memory::new();
    shader.set(0, functions.as_ptr());
    let mut node = Memory::new();
    node.set(0x10, name_in_game(game, &bone));
    let mut state = Memory::new();
    state.set_transform(0, rest);
    state.set(0x48, scene.address());
    state.set(0x50, node.address());
    state.set(0x80, wanted);
    state.set(0x94, segment as u32);
    let mut manager = vec![Vec4::ZERO; MANAGER / size_of::<Vec4>()];
    let previous = 0_usize;
    TOLD.lock().unwrap().clear();
    // SAFETY: the signature of `BGSDismembermentManager::DoCut`, and the objects have all that it reads.
    unsafe {
        game.global::<usize>(SHADER).write(shader.address());
        let cut: unsafe extern "win64" fn(*mut Vec4, *mut Memory, *const usize) -> bool = game.function(0x1_402b_1020);
        cut(manager.as_mut_ptr(), &raw mut *state, &raw const previous);
        game.global::<usize>(SHADER).write(0);
    }
    std::mem::take(&mut TOLD.lock().unwrap())
}

/// Somewhere that a bone at rest can be.
fn any_rest(random: &mut Random) -> Transform {
    let turn = [(); 4].map(|()| random.between(-1.0, 1.0));
    Transform {
        rotation: Mat3::from_quat(Quat::from_array(turn).normalize()),
        translation: Vec3::from([(); 3].map(|()| random.between(-100.0, 100.0))),
        scale: random.between(0.5, 2.0),
    }
}

/// Compares what the shader is told about a shape. Parts without triangles do not matter to it.
fn same(ours: &[u32; 84], theirs: &[u32; 84]) -> Result<(), String> {
    const NUMBERS: usize = 32;
    const PARTS: usize = 36;
    for (place, (&ours, &theirs)) in ours.iter().zip(theirs).enumerate().take(NUMBERS) {
        let is_same = match place {
            // The game leaves the fourth number of a vector as it is.
            0..20 if place % 4 == 3 => true,
            0..20 => is_close(f32::from_bits(ours), f32::from_bits(theirs)),
            20..29 => ours == theirs,
            _ => true,
        };
        if !is_same {
            let numbers = [ours, theirs].map(f32::from_bits);
            return Err(format!("number {place} is {ours:#x} and not {theirs:#x}, or {numbers:?}"));
        }
    }
    if ours[NUMBERS + 2] != theirs[NUMBERS + 2] || theirs[NUMBERS] != 1 {
        return Err(format!("{:?} instead of {:?}", &ours[NUMBERS..PARTS], &theirs[NUMBERS..PARTS]));
    }
    let parts = |told: &[u32; 84]| -> Vec<[u32; 4]> {
        let (parts, _) = told[PARTS..].as_chunks();
        let parts = parts.iter().take(told[NUMBERS + 1] as usize);
        parts.filter(|part| part[0] as u16 != 0).copied().collect()
    };
    let (ours, theirs) = (parts(ours), parts(theirs));
    if ours == theirs { Ok(()) } else { Err(format!("parts {ours:x?} instead of {theirs:x?}")) }
}

/// The game finds the place for each cut itself, and works out the plane for each shape of a mesh.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_shader_is_told_the_same() {
    ready();
    let (cuts, several) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_worn(|worn| {
        let shapes = worn.shapes();
        let mut random = worn.random();
        let names = shapes.iter().flat_map(|shape| &shape.names);
        let rest: HashMap<_, _> = names.map(|name| (*name, any_rest(&mut random))).collect();
        let game = game();
        let (scene, theirs) = load(&game, worn);
        // The game cuts all but those that stay whole, which also have to be there for it.
        let theirs: Vec<_> = theirs.into_iter().filter(|shape| !stays_whole(*shape)).collect();
        let is_same = |(ours, theirs): (&Shape<'_>, &SceneObject<'_>)| is_named(ours, &theirs.name());
        if theirs.len() != shapes.len() || !shapes.iter().zip(&theirs).all(is_same) {
            return Err(format!("{} shapes instead of {}", theirs.len(), shapes.len()));
        }
        let mut buffers = Vec::new();
        *REST.lock().unwrap() = Some(rest.clone());
        for (ours, &theirs) in shapes.iter().zip(&theirs) {
            if let Some(bones) = ours.bones {
                set_bones(&game, theirs, bones);
            }
            // They begin with what a corner consists of.
            let mut of_shape = Memory::new();
            of_shape.set(0, ours.triangles.geometry.layout.bits);
            // SAFETY: shapes have their buffers here. The signature is that of `BSDismember::CalculateBoneOriginOffset`,
            // whose actor only our stand-in gets.
            unsafe {
                theirs.set(0x148, of_shape.address());
                let find_origin: unsafe extern "win64" fn(usize, usize) = game.function(0x1_4029_94a0);
                find_origin(of_shape.address(), theirs.address());
            }
            buffers.push(of_shape);
        }
        let segments = shapes.iter().map(|shape| shape.shown.len()).max().unwrap_or(0);
        for segment in 0..segments {
            let bones: BTreeSet<_> =
                shapes.iter().flat_map(|shape| shape.cuttable(segment)).map(|(name, _)| name.to_string()).collect();
            for bone in bones {
                let bone = Name::new(&bone);
                let wanted = random.between(-5.0, 30.0);
                let at_rest = any_rest(&mut random);
                let expected = told_in_game(&game, scene, (segment, bone, wanted), &at_rest);
                let with_triangles: Vec<_> =
                    shapes.iter().filter(|shape| shape.shown.has_triangles(segment)).collect();
                let as_cut: Vec<_> = with_triangles.iter().map(|shape| shape.as_cut()).collect();
                let cut = cut::find(&as_cut, segment, [bone], wanted).ok_or("no place for a cut")?;
                let plane = cut.plane(&at_rest);
                let ours = with_triangles.iter().map(|shape| {
                    let origin = rest[&shape.names[0]] * shape.fitted.bones[0].transform;
                    let blade = Blade { place: plane.place, to_body: plane.to_body, bone: at_rest.rotation };
                    let layout = shape.triangles.geometry.layout;
                    let indices = shape.triangles.triangles.len() * 3;
                    told(layout, indices, &shape.parts(segment, bone), &blade.in_shape(&origin))
                });
                let ours: Vec<_> = ours.collect();
                if ours.len() != expected.len() {
                    return Err(format!("{segment} at {bone}: {} shapes and not {}", ours.len(), expected.len()));
                }
                for (ours, expected) in ours.iter().zip(&expected) {
                    same(ours, expected).map_err(|error| format!("{segment} at {bone}: {error}"))?;
                }
                cuts.fetch_add(ours.len(), Ordering::Relaxed);
                several.fetch_add(usize::from(ours.len() > 1), Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let (cuts, several) = (cuts.into_inner(), several.into_inner());
    println!("{cuts} cuts, {several} of them of several shapes");
    assert!(cuts > 1000 && several > 100, "only {cuts} cuts, {several} of them of several shapes");
}

/// The game's own `NiAVObject::QNoDismember`, which is part of its callers.
fn stays_whole(shape: SceneObject<'_>) -> bool {
    // SAFETY: everything that has a place has its flags here.
    unsafe { shape.get::<u64>(0x108) >> 20 & 1 != 0 }
}

fn is_named(shape: &Shape<'_>, name: &str) -> bool {
    shape.triangles.geometry.placed.object.name.eq_ignore_ascii_case(name)
}
