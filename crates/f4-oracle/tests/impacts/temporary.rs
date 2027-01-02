//! Effects that are there for a time.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{
    maths::{Transform, rotation},
    name::Name,
    random::Random,
};
use f4_formats::nif::{Block, Nif, object::IntegerData};
use f4_forms::shader::EffectShader;
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    shading::Memory,
};
use f4_scene::temporary::{
    Follower,
    blood::{Blood, BloodSettings},
    debris::{Debris, DebrisSettings, Piece},
    glow::{Cause, Glow, GlowSettings, Step, visibility},
    ground::Bend,
    run_time,
};
use glam::{Mat3, Vec3, Vec4};

use crate::{forms::Both, replace_all};

unsafe extern "win64" fn nothing() -> usize {
    0
}
unsafe extern "win64" fn yes() -> bool {
    true
}
/// Something that answers every question with itself.
static ITSELF: AtomicUsize = AtomicUsize::new(0);
unsafe extern "win64" fn itself() -> usize {
    ITSELF.load(Ordering::Relaxed)
}
/// Stands for finding somebody by their handle.
unsafe extern "win64" fn person(_: *const u32, result: *mut usize) -> usize {
    let person = ITSELF.load(Ordering::Relaxed);
    // SAFETY: the game gives a place for the person, who has the number of users here.
    unsafe {
        *result = person;
        *((person + 0x28) as *mut u32) += 1;
    }
    result as usize
}

static FADED: Mutex<[f32; 2]> = Mutex::new([1.0; 2]);
/// Stands for the virtual function `GetAlpha` of an actor.
unsafe extern "win64" fn faded(_: usize) -> f32 {
    FADED.lock().unwrap()[0]
}
/// Stands for `Actor::GetAlphaMult`.
unsafe extern "win64" fn fade_factor(_: usize) -> f32 {
    FADED.lock().unwrap()[1]
}

/// Something with functions that all give itself, but for how much one sees of it.
fn make_itself() -> Box<Memory> {
    let mut functions = vec![itself as *const () as usize; 0x200];
    functions[0x7e8 / 8] = faded as *const () as usize;
    let functions: &[usize] = Box::leak(functions.into_boxed_slice());
    let mut thing = Memory::new();
    thing.set(0, functions.as_ptr());
    thing.set(0x28, 1u32);
    ITSELF.store(thing.address(), Ordering::Relaxed);
    thing
}

fn close(ours: f32, theirs: f32) -> bool {
    (ours - theirs).abs() <= 1e-5 * theirs.abs().max(1.0)
}

/// Where `BSEffectShaderData` has the numbers of a glow.
mod data {
    pub const FILL: usize = 0x2c;
    pub const EDGE: usize = 0x3c;
    pub const FILL_SCALE: usize = 0x4c;
    pub const TEXTURE_OFFSET: usize = 0x58;
    pub const HOLE_SIZE: usize = 0x7c;
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn glows_match() {
    let mut game = game();
    let both = Both::get(&mut game);
    let functions: [(usize, *const c_void); 5] = [
        (0x1_40e1_0e10, fade_factor as _),
        (0x1_4000_ab60, person as _),
        // `CheckTextures`.
        (0x1_40c8_1a30, yes as _),
        // `StartEffectShader` and `StopEffectShader`.
        (0x1_4031_1af0, nothing as _),
        (0x1_4031_1cc0, nothing as _),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let mut target = make_itself();
    target.set(0x10, 0u64);
    let mut random = Random::new(37);
    let [mut ends, mut steps] = [0; 2];
    for (number, form) in both.ours.effect_shaders.iter().cycle().take(both.ours.effect_shaders.len() * 6).enumerate() {
        let settings: GlowSettings = game.settings(if number % 4 == 0 { number as u32 } else { 0 });
        let shader = &form.data;
        if shader.flags & EffectShader::NO_TEXTURE != 0 {
            continue;
        }
        let mut theirs = Memory::new();
        let their_lifetime = [f32::MAX, -1.0, random.between(0.0, 8.0)][random.below(3) as usize];
        let has_flare = random.below(4) != 0;
        let age = if random.below(3) == 0 { random.between(0.0, 5.0) } else { 0.0 };
        // SAFETY: the signatures of the constructor and of `CreateEffectShaderData`.
        let shown: usize = unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_40c7_ffb0)(theirs.address());
            let create: unsafe extern "win64" fn(usize, usize, usize, usize, usize) -> usize =
                game.function(0x1_4031_1570);
            create(both.theirs[&form.id], target.address(), 0, 0, 0)
        };
        // All virtual functions that are asked give something that is there.
        theirs.set(0, target.get::<usize>(0));
        theirs.set(0x10, their_lifetime);
        theirs.set(0x20, age);
        theirs.set(0x30, target.address());
        theirs.set(0xf0, both.theirs[&form.id]);
        theirs.set(0xf8, shown);
        theirs.set(0x108, if has_flare { 0.0f32 } else { 100.0 });
        let lifetime = Some(their_lifetime).filter(|&lifetime| lifetime >= 0.0);
        let mut ours = Glow::new(shader, age, lifetime, has_flare);
        for step in 0..120 {
            let seconds = random.between(0.0, 0.25);
            // Somebody, or a thing, of which one always sees all.
            let is_actor = random.below(2) == 0;
            let [shown_part, factor] = [random.between(0.0, 1.2), [1.0, 0.0, 0.3, 2.0, 2.5][random.below(5) as usize]];
            *FADED.lock().unwrap() = [shown_part, factor];
            target.set(0x1a, if is_actor { 0x41u8 } else { 0 });
            let visibility = if is_actor { visibility(shown_part, factor) } else { 1.0 };
            let cause = if random.below(60) == 0 { Cause::IsOver } else { Cause::Lasts };
            if cause == Cause::IsOver {
                theirs.set(0x40, 1u8);
            }
            match random.below(40) {
                0 => {
                    // SAFETY: the signature of `Push`.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40c8_12d0)(theirs.address()) };
                    ours.cover();
                }
                1..5 => {
                    // SAFETY: the signature of `Pop`.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40c8_12f0)(theirs.address()) };
                    ours.uncover(shader);
                }
                _ => {}
            }
            // SAFETY: the signature of `Update`.
            let goes_on = unsafe {
                game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_40c8_0570)(theirs.address(), seconds)
            };
            let about = || format!("{} in step {step}", form.id);
            let shine = match ours.update(shader, seconds, visibility, cause, &settings) {
                Step::Ends => {
                    assert!(!goes_on, "{} is still there", about());
                    ends += 1;
                    break;
                }
                Step::Shines(shine) => {
                    assert!(goes_on, "{} is gone", about());
                    shine
                }
            };
            steps += 1;
            let Some(shine) = shine else { continue };
            // SAFETY: a `BSEffectShaderData` has these there.
            let number = |offset: usize| unsafe { ((shown + offset) as *const f32).read() };
            let color = |at: usize| Vec4::from_array([0, 4, 8, 12].map(|offset| number(at + offset)));
            for (ours, theirs) in [(shine.fill, color(data::FILL)), (shine.edge, color(data::EDGE))] {
                // The sine of a large angle has few exact digits.
                assert!(ours.abs_diff_eq(theirs, 2e-4), "{}: {ours} instead of {theirs}", about());
            }
            assert!(close(shine.fill_scale, number(data::FILL_SCALE)), "{}", about());
            for (index, ours) in shine.texture_offset.to_array().into_iter().enumerate() {
                assert!(close(ours, number(data::TEXTURE_OFFSET + 4 * index)), "{}", about());
            }
            // SAFETY: as above.
            let hole_size = unsafe { ((shown + data::HOLE_SIZE) as *const u8).read() };
            assert!(shine.hole_size.abs_diff(hole_size) <= 1, "{}: {} and {hole_size}", about(), shine.hole_size);
        }
    }
    let _: GlowSettings = game.settings(0);
    println!("{} shaders, {steps} steps, {ends} ends", both.ours.effect_shaders.len());
    assert!(ends > 300 && steps > 20_000);
}

#[test]
#[ignore = "needs the game's executable"]
fn blood_on_weapons_matches() {
    let mut game = game();
    // `BSShaderUtil::SetWeaponBloodAmount`.
    // SAFETY: the arguments are not used.
    unsafe { replace_all(&mut game, &[(0x1_4281_cc70, nothing as *const c_void)]) };
    let mut random = Random::new(41);
    let mut ends = 0;
    for seed in 0..3000 {
        let settings: BloodSettings = game.settings(if seed % 3 == 0 { seed } else { 0 });
        let mut theirs = Memory::new();
        theirs.set(0x10, settings.lifetime);
        let mut ours = Blood::new(&settings);
        for _ in 0..40 {
            let amount = random.between(-0.5, 1.2);
            // SAFETY: the signatures of `AddBlood`, `SetBlood` and `Update`.
            let goes_on = unsafe {
                let set: unsafe extern "win64" fn(usize, f32, bool) = game.function(0x1_4073_92b0);
                match random.below(12) {
                    0 => {
                        game.function::<unsafe extern "win64" fn(usize, f32)>(0x1_4073_9330)(theirs.address(), amount);
                        ours.add(amount, &settings);
                    }
                    1 => {
                        set(theirs.address(), amount, true);
                        ours.set(amount, &settings);
                    }
                    2 => {
                        set(theirs.address(), amount, false);
                        ours.wash(amount);
                    }
                    _ => {}
                }
                let seconds = random.between(0.0, 1.5);
                let goes_on = game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_4073_9410)(
                    theirs.address(),
                    seconds,
                );
                assert_eq!(ours.update(seconds, &settings), goes_on, "{ours:?}");
                goes_on
            };
            assert!(close(ours.amount(), theirs.get(0x38)), "{ours:?} instead of {}", theirs.get::<f32>(0x38));
            if !goes_on {
                ends += 1;
                break;
            }
        }
    }
    let _: BloodSettings = game.settings(0);
    println!("{ends} ends");
    assert!(ends > 500);
}

static MATERIAL_FADED: Mutex<Option<f32>> = Mutex::new(None);
/// Stands for `BSShaderUtil::SetMaterialAlpha`.
unsafe extern "win64" fn fade(_: usize, visibility: f32, _: bool) {
    *MATERIAL_FADED.lock().unwrap() = Some(visibility);
}

#[test]
#[ignore = "needs the game's executable"]
fn debris_matches() {
    let mut game = game();
    let functions: [(usize, *const c_void); 5] = [
        (0x1_4026_7610, nothing as _),
        (0x1_40d5_89f0, nothing as _),
        (0x1_427a_f460, nothing as _),
        (0x1_41ba_3c40, nothing as _),
        (0x1_4281_a880, fade as _),
    ];
    // SAFETY: arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let mut mesh = make_itself();
    mesh.set(0x108, 0u64);
    let mut random = Random::new(43);
    for seed in 0..40 {
        let settings: DebrisSettings = game.settings(if seed % 2 == 0 { 0 } else { seed });
        let mut ours = Debris::default();
        let mut theirs: Vec<Box<Memory>> = Vec::new();
        for _ in 0..200 {
            for _ in 0..random.below(5) {
                let mut effect = Memory::new();
                let piece = Piece {
                    mesh: effect.address(),
                    lifetime: random.between(0.5, 20.0),
                    is_counted: random.below(4) != 0,
                    is_from_own_hand: random.below(4) == 0,
                };
                effect.set(0, mesh.get::<usize>(0));
                effect.set(0x10, piece.lifetime);
                effect.set(0x30, mesh.address());
                effect.set(0x42, u8::from(piece.is_from_own_hand));
                if piece.is_counted {
                    // SAFETY: the signatures of `AddtoDebrisCounter` and `LimitDebrisObjects`.
                    unsafe {
                        game.function::<unsafe extern "win64" fn(usize)>(0x1_4072_f9f0)(effect.address());
                        game.function::<unsafe extern "win64" fn()>(0x1_4072_fb90)();
                    }
                }
                ours.add(piece, &settings);
                theirs.push(effect);
            }
            let seconds = random.between(0.0, 0.6);
            let gone: Vec<_> = ours.update(seconds).iter().map(|piece| piece.mesh).collect();
            let seen: Vec<_> = ours.iter(&settings).map(|(piece, visibility)| (piece.mesh, visibility)).collect();
            let in_front: Vec<_> = ours.in_front().map(|piece| piece.mesh).collect();
            theirs.retain(|effect| {
                let address = effect.address();
                *MATERIAL_FADED.lock().unwrap() = None;
                // SAFETY: the signatures of `Update` and `RemoveFromDebrisCounter`, which its destructor calls.
                let goes_on = unsafe {
                    let update: unsafe extern "win64" fn(usize, f32) -> bool = game.function(0x1_4072_f880);
                    let goes_on = update(address, seconds);
                    if !goes_on {
                        game.function::<unsafe extern "win64" fn(usize)>(0x1_4072_fa70)(address);
                    }
                    goes_on
                };
                assert_eq!(gone.contains(&address), !goes_on);
                if goes_on {
                    let &(_, visibility) = seen.iter().find(|(mesh, _)| *mesh == address).unwrap();
                    assert!(close(visibility, MATERIAL_FADED.lock().unwrap().unwrap_or(1.0)));
                    assert_eq!(in_front.contains(&address), effect.get::<u8>(0x42) != 0);
                }
                goes_on
            });
            assert_eq!(theirs.len(), seen.len());
        }
        for effect in theirs {
            // SAFETY: as above.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_4072_fa70)(effect.address()) };
        }
    }
    let _: DebrisSettings = game.settings(0);
}

static LAND: Mutex<(f32, Vec3)> = Mutex::new((0.0, Vec3::ZERO));
unsafe extern "win64" fn land_height(_: usize, _: usize, height: *mut f32) -> bool {
    // SAFETY: the game gives a place for it.
    unsafe { *height = LAND.lock().unwrap().0 };
    true
}
unsafe extern "win64" fn land_normal(_: usize, _: usize, _: *mut Vec3, normal: *mut Vec3) -> bool {
    // SAFETY: as above.
    unsafe { *normal = LAND.lock().unwrap().1 };
    true
}

/// The axes of a rotation as `NiMatrix3` has them.
fn rotation_at(memory: &Memory, offset: usize) -> Mat3 {
    Mat3::from_cols(memory.get(offset), memory.get(offset + 0x10), memory.get(offset + 0x20))
}

#[test]
#[ignore = "needs the game's executable"]
fn meshes_on_the_ground_match() {
    let mut game = game();
    let functions: [(usize, *const c_void); 2] = [(0x1_400f_9fe0, land_height as _), (0x1_400f_a0a0, land_normal as _)];
    // SAFETY: the signatures are the same.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(47);
    let [mut effect, mut mesh, mut bone, mut bones] = [(); 4].map(|()| Memory::new());
    bone.set_transform(0x70, &Transform::IDENTITY);
    for step in 0..5000 {
        let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
        let place = Transform {
            rotation: rotation::from_angles(rotation::AngleOrder::Zxy, vector(3.0)),
            translation: vector(1000.0),
            scale: 1.0,
        };
        let normal =
            if step % 50 == 0 { Vec3::Z } else { (vector(1.0) * Vec3::new(1.0, 1.0, 0.0) + Vec3::Z).normalize() };
        let height = vector(1000.0).z;
        *LAND.lock().unwrap() = (height, normal);
        mesh.set_transform(0x70, &place);
        effect.set(0x88, mesh.address());
        bones.set_transform(0, &Transform::IDENTITY);
        bones.set(0x30, bone.address());
        let list = [bones.address(), 1, 1];
        // SAFETY: the signature of `SampleAdjustments`, with a list of one bone.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *const usize)>(0x1_4073_b830)(
                effect.address(),
                list.as_ptr(),
            );
        }
        let ours = Bend::new(&place, height, normal);
        assert!(close(ours.lift, bones.get(0x38)));
        let theirs = rotation_at(&bones, 0);
        // The arc cosine is least exact where the land is nearly flat.
        assert!(ours.rotation.abs_diff_eq(theirs, 1e-3), "{} instead of {theirs}", ours.rotation);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn effects_follow_as_in_the_game() {
    let game = game();
    let mut random = Random::new(53);
    let [mut effect, mut object, mut thing] = [(); 3].map(|()| Memory::new());
    let functions = [nothing as *const () as usize; 0x80];
    object.set(0, functions.as_ptr());
    thing.set(8, 5u32);
    for _ in 0..5000 {
        let mut place = |most_scale: f32| {
            let mut vector = |most: f32| Vec3::from_array([(); 3].map(|()| random.between(-most, most)));
            Transform {
                rotation: rotation::from_angles(rotation::AngleOrder::Zxy, vector(3.0)),
                translation: vector(500.0),
                scale: vector(1.0).x.abs() * most_scale + 0.3,
            }
        };
        let [start, before, after] = [place(1.0), place(1.0), place(1.0)];
        effect.set(0x10, 10.0f32);
        effect.set(0x20, 0.0f32);
        effect.set(0x30, object.address());
        effect.set(0x98, thing.address());
        effect.set_transform(0xa0, &(before.inverse() * start));
        thing.set_transform(0x70, &after);
        // SAFETY: the signature of `Update`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_4073_4e70)(effect.address(), 0.1) };
        let ours = Follower::new(&start, &before).place(&after);
        let theirs: Vec3 = object.get(0x60);
        assert!(ours.translation.distance(theirs) < 0.05, "{} instead of {theirs}", ours.translation);
        assert!(close(ours.scale, object.get(0x6c)));
        assert!(ours.rotation.abs_diff_eq(rotation_at(&object, 0x30), 1e-4));
    }
}

/// The classes of nodes, shapes and controllers that the game can load here.
fn is_needed(class: &str) -> bool {
    const PARTICLES: [&str; 7] = [
        "NiParticleSystem",
        "BSWindModifier",
        "BSPSysInheritVelocityModifier",
        "BSPSysLODModifier",
        "BSPSysScaleModifier",
        "BSPSysSimpleColorModifier",
        "BSPSysSubTexModifier",
    ];
    const OTHERS: [&str; 8] = [
        "NiNode",
        "BSTriShape",
        "NiMultiTargetTransformController",
        "NiTransformController",
        "NiVisController",
        "NiTransformInterpolator",
        "NiFloatInterpolator",
        "NiBoolInterpolator",
    ];
    OTHERS.contains(&class) || class.starts_with("NiPSys") || PARTICLES.contains(&class)
}

/// Compares the times of a mesh, unless leaving something out cuts it into pieces.
fn compare_times(game: &Game, mesh: &Nif, contents: Vec<u8>) -> Option<f32> {
    let is_left_out = |block: &Block| !is_needed(block.kind());
    let leads_on = |block: &Block| block.controller().is_some_and(|controller| controller.next.0.is_some());
    let has_root = mesh.roots.first().and_then(|&root| mesh.get(root)).is_some_and(|root| !is_left_out(root));
    // The game cannot load a system without one of its modifiers.
    let is_part = |block: &Block| leads_on(block) || block.modifier().is_some();
    if !has_root || mesh.blocks.iter().any(|block| is_left_out(block) && is_part(block)) {
        return None;
    }
    let root = game.load_scene(contents, is_needed);
    let child = crate::skin::address_of(*root.all().get(1)?)?;
    // SAFETY: all objects have the address of their parent here. The signature is that of `GetControllerLifetime`.
    let theirs = unsafe {
        let root = *((child + 0x28) as *const usize);
        game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(0x1_4073_4bf0)(0, root)
    };
    // What the game has left out is not there for us either.
    let mut mesh = mesh.clone();
    for block in mesh.blocks.iter_mut().filter(|block| is_left_out(block)) {
        *block = Block::BSXFlags(Box::new(IntegerData { name: Name::new(""), value: 0 }));
    }
    let ours = run_time(&mesh);
    assert!(close(ours.unwrap_or(-1.0), theirs), "{ours:?} instead of {theirs}");
    ours
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn effects_last_as_long_as_their_meshes() {
    let game = game();
    let mut found = Vec::new();
    for (path, archive) in archives() {
        if path.file_name().is_none_or(|name| name != "Fallout4 - Meshes.ba2") {
            continue;
        }
        for entry in archive.entries() {
            let name = path_of(entry).to_ascii_lowercase();
            if !name.starts_with("meshes\\effects\\") || !name.ends_with(".nif") {
                continue;
            }
            let contents = archive.read(entry).unwrap();
            let mesh = Nif::read(&contents).unwrap();
            found.extend(compare_times(&game, &mesh, contents));
        }
    }
    println!("{} meshes that move, the longest for {:?} s", found.len(), found.iter().copied().reduce(f32::max));
    assert!(found.len() > 50);
}
