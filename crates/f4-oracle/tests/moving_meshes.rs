//! `f4_scene::moving` against the game, which loads the same meshes and lets the same sequences run.

use std::{
    collections::BTreeMap,
    env,
    ffi::{CStr, CString, c_void},
    ops::Range,
    ptr,
    sync::{
        Mutex, Once,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::nif::{Block, Nif, particles::ParticleSystem};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game, text},
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use f4_scene::moving::{
    Births, Blend, Change, Color, Event, Moving, Number, Start, Value,
    changes::{EffectNumber, ParticleNumber, SurfaceNumber},
};
use glam::Vec3;

/// Classes that the game has to know before it loads meshes, each with what makes an object of it.
const LOADERS: [(&CStr, usize); 18] = [
    (c"BSEffectShaderProperty", 0x1_427c_a9e0),
    (c"BSEffectShaderPropertyFloatController", 0x1_428c_5d40),
    (c"BSEffectShaderPropertyColorController", 0x1_428c_6600),
    (c"BSLightingShaderProperty", 0x1_427c_c300),
    (c"BSLightingShaderPropertyFloatController", 0x1_428c_4930),
    (c"BSLightingShaderPropertyColorController", 0x1_428c_5690),
    (c"BSNiAlphaPropertyTestRefController", 0x1_428c_6840),
    (c"BSFrustumFOVController", 0x1_41c4_a850),
    (c"BSMasterParticleSystem", 0x1_41cf_9fe0),
    (c"BSPSysInheritVelocityModifier", 0x1_41c5_ca10),
    (c"BSPSysRecycleBoundModifier", 0x1_41c7_edc0),
    (c"BSParentVelocityModifier", 0x1_41cf_c080),
    (c"BSBlastNode", 0x1_41cc_0440),
    (c"BSDamageStage", 0x1_41cc_08a0),
    (c"BSLeafAnimNode", 0x1_427d_39b0),
    (c"BSTreeNode", 0x1_427d_41d0),
    (c"BSSubIndexTriShape", 0x1_41cd_4e50),
    (c"BSMeshLODTriShape", 0x1_428b_d030),
];

/// Whether the game loads the blocks of a class here. It does without what does not move, without what needs other
/// threads, and particles do not age.
fn is_needed(class: &str) -> bool {
    const LEFT_OUT: [&str; 22] = [
        "BSXFlags",
        "BSBound",
        "BSBoneLODExtraData",
        "BSEyeCenterExtraData",
        "BSBehaviorGraphExtraData",
        "BSConnectPoint::Parents",
        "BSConnectPoint::Children",
        "BSFurnitureMarkerNode",
        "BSClothExtraData",
        "NiExtraData",
        "NiStringExtraData",
        "NiStringsExtraData",
        "NiIntegerExtraData",
        "NiBinaryExtraData",
        "BSPackedCombinedSharedGeomDataExtra",
        "BSShaderTextureSet",
        "BSSkyShaderProperty",
        "BSWaterShaderProperty",
        "BSLagBoneController",
        "BSProceduralLightningController",
        "BSLightingShaderPropertyUShortController",
        "NiPSysUpdateCtlr",
    ];
    !LEFT_OUT.contains(&class)
        && !class.starts_with("bhk")
        && !class.starts_with("BSSkin")
        && !class.starts_with("BSMultiBoundAABB")
        && !class.starts_with("BSMultiBoundOBB")
        && class != "BSMultiBound"
        && class != "BSPSysMultiTargetEmitterCtlr"
}

/// Whether the game does not find controllers here, as they come after one that it does without.
fn loses_controllers(mesh: &Nif) -> bool {
    let is_found = |block: &Block| block.controller().is_none() || is_needed(block.kind());
    let is_followed = |block: &Block| {
        let next = block.controller().and_then(|controller| mesh.get(controller.next));
        next.is_some_and(|next| is_needed(next.kind()))
    };
    mesh.blocks.iter().any(|block| !is_found(block) && is_followed(block))
}

fn prepare(game: &Game, mesh: &[u8]) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(mesh.to_vec(), |class| class == "NiNode");
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the addresses of what makes an object of each class.
        // The other functions set up which numbers the controllers change, as when the game starts.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            for (class, create) in LOADERS {
                register(class.as_ptr(), create);
            }
            for start in [0x1_428c_5f40, 0x1_428c_6560, 0x1_428c_4b50, 0x1_428c_5880] {
                game.function::<unsafe extern "win64" fn()>(start)();
            }
        }
    });
}

/// Stands for `BSShaderProperty::SetMaterial`, which would look for an equal one that is known. Each gets a copy here.
unsafe extern "win64" fn copy_material(property: *mut Memory, material: *const u8, _: bool) {
    /// The size of the largest one.
    const SIZE_OF_MATERIAL: usize = 0xf0;
    const MATERIAL: usize = 0x58;
    let mut copy = ptr::null_mut();
    if !material.is_null() {
        copy = Box::into_raw(Memory::new()).cast::<u8>();
        // SAFETY: the game makes materials in memory of which there is more, and there is room for the copy.
        unsafe { copy.copy_from(material, SIZE_OF_MATERIAL) };
    }
    // SAFETY: every property of this kind has its material there.
    unsafe { property.byte_add(MATERIAL).cast::<*mut u8>().write_unaligned(copy) };
}

/// Runs something for which the game keeps a material for each look and loads no textures.
fn with_copied_materials<R>(game: &mut Game, run: impl FnOnce(&Game) -> R) -> R {
    const SET_MATERIAL: usize = 0x1_427b_c560;
    // SAFETY: the signature of what is replaced. Other tests need it.
    unsafe { game.with_replaced(SET_MATERIAL, copy_material as *const c_void, run) }
}

/// The values in a mesh that can change, by the number of the block and by what they are.
type State = BTreeMap<(usize, String), Vec<f32>>;

/// Something in the scene, and the number of its block.
type Pair<'a> = (usize, SceneObject<'a>);

/// What is in the scene with the numbers of the blocks, or nothing if the game has it in another way.
fn pairs<'a>(mesh: &Nif, root: SceneObject<'a>) -> Result<Vec<Pair<'a>>, String> {
    fn blocks(mesh: &Nif, number: usize, all: &mut Vec<usize>) {
        all.push(number);
        for child in mesh.blocks[number].node().iter().flat_map(|node| &node.children) {
            if let Some(child) = child.0.filter(|&child| is_needed(mesh.blocks[child].kind())) {
                blocks(mesh, child, all);
            }
        }
    }
    let mut numbers = Vec::new();
    blocks(mesh, mesh.roots[0].0.ok_or("no root")?, &mut numbers);
    let objects = root.all();
    let name = |number: usize| mesh.blocks[number].placed().map(|placed| placed.object.name.to_string());
    let is_same = |(&number, object): (&usize, &SceneObject)| {
        name(number).is_some_and(|name| name.eq_ignore_ascii_case(&object.name()))
    };
    if numbers.len() != objects.len() || !numbers.iter().zip(&objects).all(is_same) {
        return Err(format!("{} objects instead of {}, or with other names", numbers.len(), objects.len()));
    }
    Ok(numbers.into_iter().zip(objects).collect())
}

/// What an object refers to at an offset, if it refers to anything.
fn link(object: SceneObject<'_>, offset: usize) -> Option<SceneObject<'_>> {
    // SAFETY: the callers give the offsets of fields that hold the address of another object, or 0.
    unsafe { (object.get::<usize>(offset) != 0).then(|| object.at(offset)) }
}

/// The controllers of an object.
fn controllers(object: SceneObject<'_>) -> impl Iterator<Item = SceneObject<'_>> {
    const FIRST: usize = 0x18;
    const NEXT: usize = 0x40;
    std::iter::successors(link(object, FIRST), |&controller| link(controller, NEXT))
}

/// The numbers of modifiers that controllers change, and where the game has them.
const PARTICLE_NUMBERS: [(&str, ParticleNumber, usize); 8] = [
    ("NiPSysEmitterSpeedCtlr", ParticleNumber::Speed, 0x34),
    ("NiPSysEmitterDeclinationCtlr", ParticleNumber::Declination, 0x3c),
    ("NiPSysEmitterDeclinationVarCtlr", ParticleNumber::DeclinationVariation, 0x40),
    ("NiPSysEmitterInitialRadiusCtlr", ParticleNumber::Radius, 0x5c),
    ("NiPSysEmitterLifeSpanCtlr", ParticleNumber::LifeSpan, 0x64),
    ("NiPSysGravityStrengthCtlr", ParticleNumber::Gravity, 0x48),
    ("NiPSysInitialRotSpeedCtlr", ParticleNumber::RotationSpeed, 0x30),
    ("NiPSysInitialRotSpeedVarCtlr", ParticleNumber::RotationSpeedVariation, 0x34),
];

/// The numbers of materials of surfaces that controllers change in the owner's files, and where the game has them.
const SURFACE_NUMBERS: [(SurfaceNumber, usize); 6] = [
    (SurfaceNumber::Refraction, 0x84),
    (SurfaceNumber::Alpha, 0x80),
    (SurfaceNumber::OffsetU, 0x0c),
    (SurfaceNumber::OffsetV, 0x10),
    (SurfaceNumber::ScaleU, 0x1c),
    (SurfaceNumber::ScaleV, 0x20),
];

const EFFECT_NUMBERS: [(EffectNumber, usize); 10] = [
    (EffectNumber::ColorScale, 0x84),
    (EffectNumber::FalloffStart, 0x38),
    (EffectNumber::FalloffStop, 0x3c),
    (EffectNumber::StartAlpha, 0x40),
    (EffectNumber::StopAlpha, 0x44),
    (EffectNumber::Alpha, 0x54),
    (EffectNumber::OffsetU, 0x0c),
    (EffectNumber::ScaleU, 0x1c),
    (EffectNumber::OffsetV, 0x10),
    (EffectNumber::ScaleV, 0x20),
];

/// All values of a scene in the game that can change.
fn original_state(mesh: &Nif, pairs: &[Pair]) -> State {
    let mut state = State::new();
    for &(number, object) in pairs {
        let mut set = |block: usize, what: String, value: &[f32]| {
            state.insert((block, what), value.to_vec());
        };
        // SAFETY: these are the fields of `NiAVObject`, `NiLight`, `NiCamera`, `BSGeometry`, `NiAlphaProperty`, the two
        // shaders and their materials, `NiPSysModifier` and those based on it, each of an object of that class.
        unsafe {
            let axes: [[f32; 4]; 4] = object.get(0x30);
            let [x, y, z, [a, b, c, scale]] = axes;
            set(number, "translation".into(), &[a, b, c]);
            set(number, "rotation".into(), &[x, y, z].map(|[x, y, z, _]| [x, y, z]).concat());
            set(number, "scale".into(), &[scale]);
            set(number, "shown".into(), &[f32::from(u8::from(object.get::<u64>(0x108) & 1 == 0))]);
            match &mesh.blocks[number] {
                Block::NiPointLight(_) => {
                    set(number, format!("{:?}", Color::Ambient), &object.get::<[f32; 3]>(0x120));
                    set(number, format!("{:?}", Color::Diffuse), &object.get::<[f32; 3]>(0x12c));
                    set(number, format!("{:?}", Number::Reach), &[object.get(0x138)]);
                    set(number, format!("{:?}", Number::Brightness), &[object.get(0x144)]);
                }
                Block::NiCamera(_) => set(number, format!("{:?}", Number::ViewWidth), &[object.get(0x164)]),
                Block::NiParticleSystem(system) => {
                    for controller in controllers(object).filter(|controller| controller.is("NiPSysModifierCtlr")) {
                        let Some(modifier) = link(controller, 0x58) else { continue };
                        let Some(block) = modifier_block(mesh, system, controller) else { continue };
                        set(block, "active".into(), &[modifier.get::<u8>(0x28).into()]);
                        for (class, number, offset) in PARTICLE_NUMBERS {
                            if controller.is(class) {
                                set(block, format!("{:?}", Number::Particles(number)), &[modifier.get(offset)]);
                            }
                        }
                    }
                }
                _ => {}
            }
            let geometry = match &mesh.blocks[number] {
                Block::NiParticleSystem(system) => Some(&system.geometry),
                block => block.shape().map(|shape| &shape.geometry),
            };
            let Some(geometry) = geometry else { continue };
            if let (Some(alpha), Some(block)) = (link(object, 0x130), geometry.alpha.0) {
                set(block, format!("{:?}", Number::AlphaThreshold), &[alpha.get::<u8>(0x2a).into()]);
            }
            let (Some(shader), Some(block)) = (link(object, 0x138), geometry.shader.0) else { continue };
            let Some(material) = link(shader, 0x58) else { continue };
            if shader.is("BSEffectShaderProperty") {
                for (number, offset) in EFFECT_NUMBERS {
                    set(block, format!("{:?}", Number::Effect(number)), &[material.get(offset)]);
                }
                set(block, format!("{:?}", Color::Effect), &material.get::<[f32; 3]>(0x48));
            } else if shader.is("BSLightingShaderProperty") {
                for (number, offset) in SURFACE_NUMBERS {
                    set(block, format!("{:?}", Number::Surface(number)), &[material.get(offset)]);
                }
                set(block, format!("{:?}", Number::Surface(SurfaceNumber::EmissiveScale)), &[shader.get(0xc8)]);
                set(block, format!("{:?}", Color::Specular), &material.get::<[f32; 3]>(0x38));
                if let Some(emissive) = link(shader, 0xb8) {
                    set(block, format!("{:?}", Color::Emissive), &emissive.get::<[f32; 3]>(0));
                }
            }
        }
    }
    state
}

/// Puts what we change into a state.
fn apply(changes: &[Change], state: &mut State) {
    for Change { block, value } in changes {
        let mut set = |what: String, value: &[f32]| {
            state.insert((*block, what), value.to_vec());
        };
        match value {
            Value::Translation(translation) => set("translation".into(), &translation.to_array()),
            Value::Rotation(rotation) => set("rotation".into(), &rotation.to_cols_array()),
            Value::Scale(scale) => set("scale".into(), &[*scale]),
            Value::Shown(shown) => set("shown".into(), &[f32::from(u8::from(*shown))]),
            Value::Active(active) => set("active".into(), &[f32::from(u8::from(*active))]),
            Value::Number(number, value) => {
                // The game keeps the cosines of these, and no effect is less than invisible.
                let value = match number {
                    Number::Effect(EffectNumber::FalloffStart | EffectNumber::FalloffStop) => value.to_radians().cos(),
                    Number::Effect(EffectNumber::Alpha) => value.max(0.0),
                    _ => *value,
                };
                set(format!("{number:?}"), &[value]);
            }
            Value::Color(color, value) => {
                let other = match color {
                    Color::Diffuse => Some(Color::Ambient),
                    Color::Ambient => Some(Color::Diffuse),
                    _ => None,
                };
                set(format!("{color:?}"), &value.to_array());
                other.into_iter().for_each(|other| set(format!("{other:?}"), &Vec3::ZERO.to_array()));
            }
            Value::Births(_) => {}
        }
    }
}

/// The modifier in a block of a particle system that a controller of the game changes.
fn modifier_block(mesh: &Nif, system: &ParticleSystem, controller: SceneObject<'_>) -> Option<usize> {
    let name = link(controller, 0x58)?.name();
    let is_it = |block: &usize| mesh.blocks[*block].modifier().is_some_and(|modifier| *modifier.name == *name);
    system.modifiers.iter().filter_map(|link| link.0).find(is_it)
}

/// The controllers of the game that make particles, each with the block of its emitter.
fn emitters<'a>(mesh: &Nif, pairs: &[Pair<'a>]) -> Vec<(usize, SceneObject<'a>)> {
    let mut emitters = Vec::new();
    for &(number, object) in pairs {
        let Block::NiParticleSystem(system) = &mesh.blocks[number] else { continue };
        let all = controllers(object).filter(|controller| controller.is("NiPSysEmitterCtlr"));
        emitters.extend(all.filter_map(|controller| Some((modifier_block(mesh, system, controller)?, controller))));
    }
    emitters
}

/// Compares what time it is for emitters, and gives how many there were.
fn compare_births(mesh: &Nif, changes: &[Change], emitters: &[(usize, SceneObject)]) -> Result<usize, String> {
    const LAST_TIME: usize = 0x70;
    let mut count = 0;
    for change in changes {
        let Value::Births(Some(Births { shown, time: Some(time), .. })) = change.value else { continue };
        // The game does not look at the time if an emitter is off for good.
        let Some(Block::NiBoolInterpolator(shown)) = mesh.blocks.get(shown) else { continue };
        if mesh.get(shown.keys).is_none() {
            continue;
        }
        let same: Vec<_> = emitters.iter().filter(|(block, _)| *block == change.block).collect();
        let [(_, controller)] = same[..] else { continue };
        // SAFETY: the type of this field of a `NiPSysEmitterCtlr`.
        let expected: f32 = unsafe { controller.get(LAST_TIME) };
        if (time - expected).abs() > 1e-5 * expected.abs().max(1.0) {
            return Err(format!("it is {time} instead of {expected} for the emitter in {}", change.block));
        }
        count += 1;
    }
    Ok(count)
}

/// How many numbers were the same to the last bit, and how many were only nearly so.
#[derive(Default)]
struct Counts {
    same: AtomicUsize,
    near: AtomicUsize,
}

/// Compares what we have with what the game has.
fn compare(mesh: &Nif, ours: &State, theirs: &State, counts: &Counts) -> Result<(), String> {
    /// How much a number can differ, and by which part of it. Sines and the order of sums are not the same everywhere.
    const TOLERANCE: f32 = 2e-5;
    for (key @ (block, what), theirs) in theirs {
        let ours = &ours[key];
        let is_near = |a: f32, b: f32| match what.as_str() {
            // It is a whole number, so the last bit before can make a difference of 1.
            "AlphaThreshold" => (a - b).abs() <= 1.0,
            _ => (a - b).abs() <= TOLERANCE * b.abs().max(1.0),
        };
        for (a, b) in ours.iter().zip(theirs) {
            if a.to_bits() == b.to_bits() {
                counts.same.fetch_add(1, Ordering::Relaxed);
            } else if is_near(*a, *b) {
                counts.near.fetch_add(1, Ordering::Relaxed);
            } else {
                let kind = mesh.blocks[*block].kind();
                return Err(format!("{what} of {kind} {block}: {ours:?} instead of {theirs:?}"));
            }
        }
    }
    Ok(())
}

/// The sequences of a scene in the game, and a reference in the world that has the scene.
struct Sequences<'a> {
    game: &'a Game,
    manager: SceneObject<'a>,
    reference: Box<Memory>,
    _functions: Box<[*const c_void; 256]>,
}

/// What [`note_sound`] was asked for.
static SOUNDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Stands for `BGSAudio::GetSoundDescriptor`. There is no such sound.
unsafe extern "win64" fn note_sound(name: *const u8) -> usize {
    // SAFETY: the game gives it the name.
    SOUNDS.lock().unwrap().push(unsafe { text(name) });
    0
}

/// Stands for `TESObjectREFR::Get3D`. The reference has the scene where nothing else looks.
unsafe extern "win64" fn scene_of(reference: *const Memory) -> usize {
    // SAFETY: the reference is the one of `Sequences`.
    unsafe { (*reference).get(SCENE) }
}

const SCENE: usize = 0x800;

impl<'a> Sequences<'a> {
    /// The sequences of a scene, if it has any.
    fn new(game: &'a Game, root: SceneObject<'a>) -> Option<Self> {
        const GET_3D: usize = 0x460 / 8;
        let manager = controllers(root).find(|controller| controller.is("NiControllerManager"))?;
        let mut functions = Box::new([nothing as *const c_void; 256]);
        functions[GET_3D] = scene_of as *const c_void;
        let mut reference = Memory::new();
        reference.set(0, functions.as_ptr());
        // Its form, which is of no kind that opens.
        reference.set(0xe0, Box::leak(Memory::new()).address());
        // SAFETY: a controller refers to its object here, which is the root for a manager.
        reference.set(SCENE, unsafe { manager.get::<usize>(0x38) });
        Some(Self { game, manager, reference, _functions: functions })
    }

    fn sequence(&self, number: usize) -> SceneObject<'a> {
        // SAFETY: the manager has a list of its sequences here, and the callers only ask for those that there are.
        unsafe { self.manager.at(0x50).at(number * 8) }
    }

    fn address(&self, number: usize) -> usize {
        // SAFETY: as above.
        unsafe { self.manager.at(0x50).get(number * 8) }
    }

    fn count(&self) -> usize {
        // SAFETY: the length of that list.
        unsafe { self.manager.get::<u16>(0x5a) }.into()
    }

    fn set_playing(&self, can_play: bool) {
        const ACTIVE: u16 = 8;
        // SAFETY: a controller has its flags here.
        unsafe { self.manager.set(0x10, self.manager.get::<u16>(0x10) & !ACTIVE | if can_play { ACTIVE } else { 0 }) };
    }

    fn can_play(&self) -> bool {
        // SAFETY: as above.
        unsafe { self.manager.get::<u16>(0x10) & 8 != 0 }
    }

    /// Runs the script function `PlayGamebryoAnimation`.
    fn play(&self, name: &str, from_beginning: bool, ease_in: f32) {
        let name = self.name(name);
        type Play = unsafe extern "win64" fn(usize, u32, *const Memory, *const usize, bool, f32) -> bool;
        // SAFETY: the signature, and the reference has all that it asks for. It uses the machine only for complaints.
        let has_played = unsafe {
            self.game.function::<Play>(0x1_4140_bd60)(0, 0, &raw const *self.reference, &name, from_beginning, ease_in)
        };
        assert!(has_played, "the game does not find the sequence");
    }

    /// A `BSFixedString`.
    fn name(&self, name: &str) -> usize {
        let (name, mut entry) = (CString::new(name).unwrap(), 0_usize);
        // SAFETY: the signature of its constructor.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x1_41b4_1d40)(
                &mut entry,
                name.as_ptr(),
            );
        }
        entry
    }

    fn start(&self, number: usize, start: &Start) {
        self.set_playing(true);
        type Activate = unsafe extern "win64" fn(usize, i8, bool, f32, f32, usize, bool) -> bool;
        let Start { from_beginning, weight, ease_in, priority } = *start;
        // SAFETY: the signature of `NiControllerSequence::Activate`.
        unsafe {
            self.game.function::<Activate>(0x1_41c1_5670)(
                self.address(number),
                priority,
                from_beginning,
                weight,
                ease_in,
                0,
                false,
            );
        }
    }

    fn stop(&self, number: usize, ease_out: f32) {
        // SAFETY: the signature of `NiControllerSequence::Deactivate`.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, f32, bool) -> bool>(0x1_41c1_57b0)(
                self.address(number),
                ease_out,
                false,
            );
        }
    }

    fn blend(&self, from: usize, to: usize, blend: &Blend) -> bool {
        self.set_playing(true);
        type StartBlend = unsafe extern "win64" fn(usize, usize, f32, f32, i32, f32, f32, usize) -> bool;
        let Blend { duration, time, weights: [weight, other_weight], priority } = *blend;
        // SAFETY: the signature of `NiControllerSequence::StartBlend`.
        unsafe {
            self.game.function::<StartBlend>(0x1_41c1_5900)(
                self.address(from),
                self.address(to),
                duration,
                time,
                priority.into(),
                weight,
                other_weight,
                0,
            )
        }
    }

    /// Lets all clocks of the scene run from their start.
    fn restart(&self) {
        // SAFETY: the signature of `NiTimeController::StartAnimations`, and a manager refers to the root here.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize)>(0x1_41ba_6b50)(self.manager.get(0x38));
        }
    }

    /// Does what happens when the reference gets into the world, and gives the time of the world.
    fn begin_idle(&self) -> f32 {
        const WORLD_TIME: usize = 0x1_458d_08b4;
        // SAFETY: the signature of `TESObjectREFR::InitNonNPCAnimation`, and the reference has all that it asks for.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*const Memory, usize) -> bool>(0x1_4040_90b0)(
                &raw const *self.reference,
                self.manager.get(0x38),
            );
            *self.game.global::<f32>(WORLD_TIME)
        }
    }

    fn set_weight(&self, number: usize, weight: f32) {
        // SAFETY: a sequence has its weight here.
        unsafe { self.sequence(number).set(0x30, weight) };
    }

    fn set_phase(&self, number: usize, phase: f32) {
        // SAFETY: the signature of `NiControllerSequence::SetPhase`.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, f32, bool)>(0x1_41c1_36f0)(
                self.address(number),
                phase,
                false,
            );
        }
    }

    /// Lets each text ask for a sound with a name of its own, as most of them do not ask for any.
    fn name_texts(&self) {
        for number in 0..self.count() {
            let Some(texts) = link(self.sequence(number), 0x38) else { continue };
            // SAFETY: a sequence has its `NiTextKeyExtraData` here, which has the number of its keys and a list of them.
            // Each is a time and a `BSFixedString`.
            unsafe {
                for index in 0..texts.get::<u32>(0x18) as usize {
                    texts.at(0x20).set(index * 16 + 8, self.name(&format!("Sound: {}", sound_name(number, index))));
                }
            }
        }
    }

    /// Does what `TESObjectREFR::UpdateAnimation_Controllers` does once in each frame: the sounds that were asked for,
    /// and the sequences that have ended.
    fn events(&self) -> (Vec<String>, Vec<usize>) {
        let mut finished = Vec::new();
        if !self.can_play() {
            return Default::default();
        }
        SOUNDS.lock().unwrap().clear();
        let mut is_any = false;
        for number in 0..self.count() {
            // SAFETY: a sequence has its state here, and the signature is that of `PlaySequenceSounds`.
            let is_over = unsafe {
                if self.sequence(number).get::<u32>(0x68) == 0 {
                    continue;
                }
                let play_sounds: unsafe extern "win64" fn(usize, *const Memory) -> bool =
                    self.game.function(0x1_4043_1d00);
                play_sounds(self.address(number), &raw const *self.reference)
            };
            if is_over {
                self.stop(number, 0.0);
                finished.push(number);
            }
            is_any |= !is_over;
        }
        self.set_playing(is_any);
        (SOUNDS.lock().unwrap().clone(), finished)
    }
}

fn sound_name(sequence: usize, index: usize) -> String {
    format!("S{sequence}T{index}")
}

/// Does the same to our sequences and to those of the game.
fn disturb(ours: &mut Moving, theirs: &Sequences, random: &mut Random) {
    let count = ours.sequences().len() as u32;
    let number = random.below(count) as usize;
    let ease = if random.below(2) == 0 { 0.0 } else { random.unit() };
    let from_beginning = random.below(2) == 0;
    let weight = 0.25 + random.unit();
    let priority = random.below(3) as i8;
    match random.below(9) {
        8 => {
            ours.restart();
            theirs.restart();
        }
        0 | 1 => {
            let name = ours.sequences()[number].name;
            assert!(ours.play(&name, from_beginning, ease));
            theirs.play(&name, from_beginning, ease);
        }
        2 | 3 => {
            let start = Start { from_beginning, weight, ease_in: ease, priority };
            ours.start(number, &start);
            theirs.start(number, &start);
        }
        4 => {
            ours.stop(number, ease);
            theirs.stop(number, ease);
        }
        5 => {
            ours.set_weight(number, weight);
            theirs.set_weight(number, weight);
        }
        6 => {
            ours.set_phase(number, ease * 10.0);
            theirs.set_phase(number, ease * 10.0);
        }
        _ => {
            let to = random.below(count) as usize;
            let time = random.unit() * ours.sequences()[to].end;
            let blend = Blend { duration: ease, time, weights: [weight, 1.0], priority };
            if to != number {
                assert_eq!(ours.blend(number, to, &blend), theirs.blend(number, to, &blend));
            }
        }
    }
}

/// Where each block of a file is.
fn places_of_blocks(mesh: &Nif, file: &[u8]) -> Vec<Range<usize>> {
    const SIZE_OF_ROOTS: usize = 4;
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let count = mesh.blocks.len();
    let end = file.len() - SIZE_OF_ROOTS - 4 * mesh.roots.len();
    // The sizes are somewhere in the head, and together they are all that comes after it.
    let first_line = file.iter().position(|&byte| byte == b'\n').unwrap() + 1;
    let mut at = first_line + 17;
    for _ in 0..4 {
        at += 1 + usize::from(file[at]);
    }
    let classes = u16::from_le_bytes([file[at], file[at + 1]]);
    at += 2;
    for _ in 0..classes {
        at += 4 + number(at);
    }
    at += 2 * count;
    let sizes: Vec<_> = (0..count).map(|block| number(at + 4 * block)).collect();
    let mut start = end - sizes.iter().sum::<usize>();
    let place = |size: usize| {
        start += size;
        start - size..start
    };
    sizes.into_iter().map(place).collect()
}

/// Gives a mesh what the original can do and hardly any file uses: other curves, tension, ways that turn and lean,
/// priorities, other speeds, and sequences that are left out if they count too little.
fn vary(mesh: &Nif, file: &mut [u8], random: &mut Random) {
    const LINEAR: u32 = 1;
    const BEZIER: u32 = 2;
    const TCB: u32 = 3;
    const STEP: u32 = 5;
    let places = places_of_blocks(mesh, file);
    let sequences = mesh.blocks.iter().filter(|block| matches!(block, Block::NiControllerSequence(_))).count();
    for (block, place) in mesh.blocks.iter().zip(places) {
        let bytes = &mut file[place];
        let number = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let set = |bytes: &mut [u8], at: usize, value: f32| {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        match block {
            Block::NiTransformData(_) | Block::NiFloatData(_) | Block::NiPosData(_) => {
                // How many keys, the kind of curve, and then the keys, each with its time in front.
                let (count, size) = match block {
                    _ if number(bytes, 0) == 0 => continue,
                    Block::NiTransformData(_) => (number(bytes, 0) as usize, 20),
                    Block::NiPosData(_) => (number(bytes, 0) as usize, 16),
                    _ => (number(bytes, 0) as usize, 8),
                };
                let kind = match (number(bytes, 4), block) {
                    (LINEAR, Block::NiTransformData(_)) => [LINEAR, BEZIER, STEP][random.below(3) as usize],
                    (LINEAR, _) => [LINEAR, STEP][random.below(2) as usize],
                    (kind, _) => kind,
                };
                bytes[4..8].copy_from_slice(&kind.to_le_bytes());
                if kind == TCB {
                    for key in 0..count {
                        for part in 0..3 {
                            set(bytes, 8 + key * (size + 12) + size + part * 4, random.signed_unit());
                        }
                    }
                }
            }
            Block::NiPathInterpolator(_) => {
                let flags = random.below(0x80) as u16;
                bytes[..2].copy_from_slice(&flags.to_le_bytes());
                bytes[2..6].copy_from_slice(&[1, -1_i32][random.below(2) as usize].to_le_bytes());
                // Where a closed way begins, smoothing can give axes that are not at right angles. Each side makes another
                // rotation of them.
                let is_closed_and_flips = flags & 0b110 == 0b100;
                set(bytes, 10, if is_closed_and_flips { 0.0 } else { random.unit() * 0.2 });
                bytes[14..16].copy_from_slice(&(random.below(3) as u16).to_le_bytes());
            }
            Block::NiBlendFloatInterpolator(_) | Block::NiBlendPoint3Interpolator(_) => {
                // The original still counts who has gone if there were three or more, and then nothing changes any more.
                if sequences <= 2 && random.below(3) == 0 {
                    bytes[0] |= 2;
                }
            }
            Block::NiControllerSequence(sequence) => {
                for item in 0..sequence.items.len() {
                    bytes[12 + 29 * item + 8] = [0, 1, 200, 255][random.below(4) as usize];
                }
                set(bytes, 12 + 29 * sequence.items.len() + 12, 0.5 + random.unit());
            }
            _ => {}
        }
    }
}

/// Whether a file is looked at: one of so many, and those with ways or with tension in rotations, which are rare. All are if `F4_ALL_MESHES` is set.
fn is_sampled(path: &str) -> bool {
    const ONE_OF: u32 = 8;
    const RARE: [&str; 2] = ["vltgeardoor", "cgnuke"];
    let path = path.to_ascii_lowercase();
    let sum = path.bytes().fold(0_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
    path.ends_with(".nif")
        && (sum.is_multiple_of(ONE_OF)
            || RARE.iter().any(|name| path.contains(name))
            || env::var_os("F4_ALL_MESHES").is_some())
}

#[derive(Default)]
struct Tally {
    meshes: AtomicUsize,
    with_sequences: AtomicUsize,
    skipped: AtomicUsize,
    sounds: AtomicUsize,
    finished: AtomicUsize,
    births: AtomicUsize,
    numbers: Counts,
}

/// Runs a mesh here and in the game for some time.
fn run(game: &Game, mesh: &Nif, contents: Vec<u8>, seed: u32, tally: &Tally) -> Result<(), String> {
    const STEPS: u32 = 80;
    prepare(game, &contents);
    let root = game.load_scene(contents, is_needed);
    let pairs = pairs(mesh, root)?;
    let mut ours = Moving::new(mesh);
    let theirs = Sequences::new(game, root);
    if theirs.as_ref().map_or(0, Sequences::count) != ours.sequences().len() {
        return Err("other sequences".into());
    }
    if let Some(theirs) = &theirs {
        theirs.name_texts();
        tally.with_sequences.fetch_add(1, Ordering::Relaxed);
    }
    let emitters = emitters(mesh, &pairs);
    let mut random = Random::new(seed);
    let mut state = original_state(mesh, &pairs);
    let mut now = 0.0;
    if let Some(theirs) = theirs.as_ref().filter(|_| random.below(2) == 0) {
        let time = theirs.begin_idle();
        apply(&ours.begin_idle(time), &mut state);
        compare(mesh, &state, &original_state(mesh, &pairs), &tally.numbers)
            .map_err(|error| format!("when it gets into the world: {error}"))?;
    }
    for step in 0..STEPS {
        if let Some(theirs) = &theirs
            && random.below(5) == 0
        {
            disturb(&mut ours, theirs, &mut random);
        }
        // Many keys are at a thirtieth of a second.
        now += if random.below(2) == 0 { 0.001 + random.unit() * 0.4 } else { (1 + random.below(9)) as f32 / 30.0 };
        root.update(Some(now));
        let changes = ours.update(now);
        apply(&changes, &mut state);
        let at = |error| format!("step {step} at {now}: {error}");
        tally.births.fetch_add(compare_births(mesh, &changes, &emitters).map_err(at)?, Ordering::Relaxed);
        compare(mesh, &state, &original_state(mesh, &pairs), &tally.numbers).map_err(at)?;
        let Some(theirs) = &theirs else { continue };
        let (mut sounds, mut finished) = (Vec::new(), Vec::new());
        for event in ours.events() {
            match event {
                Event::Text { sequence, index, .. } => sounds.push(sound_name(sequence, index)),
                Event::Finished { sequence } => finished.push(sequence),
            }
        }
        let expected = theirs.events();
        tally.sounds.fetch_add(sounds.len(), Ordering::Relaxed);
        tally.finished.fetch_add(finished.len(), Ordering::Relaxed);
        if (&sounds, &finished) != (&expected.0, &expected.1) {
            return Err(at(format!("{sounds:?} and {finished:?} instead of {expected:?}")));
        }
    }
    tally.meshes.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

/// Runs the meshes, or what [`vary`] makes of them.
fn run_all(is_varied: bool) {
    let tally = Tally::default();
    let archives = archives();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let sample: Vec<_> = entries.filter(|(_, entry)| is_sampled(path_of(entry))).collect();
    let run_one = |mut contents: Vec<u8>| {
        // Another test looks at the meshes that cannot be read.
        let Ok(mut mesh) = Nif::read(&contents) else { return Ok(()) };
        if Moving::new(&mesh).is_empty() {
            return Ok(());
        }
        if !mesh.get(mesh.roots[0]).is_some_and(|root| is_needed(root.kind())) || loses_controllers(&mesh) {
            tally.skipped.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let seed = contents.len() as u32;
        if is_varied {
            vary(&mesh, &mut contents, &mut Random::new(seed));
            mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        }
        let mut game = game();
        // SAFETY: the signatures, and the type of the global, which says which of two places for textures is next. The
        // second function would read the file with the parts of a body.
        unsafe {
            game.replace(0x1_4082_f700, note_sound as *const c_void);
            game.replace(0x1_41d2_a2f0, nothing as *const c_void);
            // These load the textures of materials, free materials, which the copies must outlive, and count emitters.
            for address in [0x1_4288_4cc0, 0x1_4288_5350, 0x1_4282_5b50, 0x1_41cd_5e40] {
                game.replace(address, nothing as *const c_void);
            }
            game.global::<u32>(0x1_4672_1cc8).write(game.global::<u32>(0x1_4672_1cc4).read());
        }
        with_copied_materials(&mut game, |game| run(game, &mesh, contents, seed, &tally))
    };
    each(&sample, |(archive, entry)| {
        let contents = archive.read(entry).map_err(|error| error.to_string());
        contents.and_then(run_one).map_err(|error| format!("{}: {error}", path_of(entry)))
    });
    let count = |number: &AtomicUsize| number.load(Ordering::Relaxed);
    let Tally { meshes, with_sequences, skipped, sounds, finished, births, numbers } = &tally;
    println!(
        "{} meshes, {} with sequences, {} skipped; {} sounds, {} ends, {} times of emitters; {} numbers are the same, {} nearly",
        count(meshes),
        count(with_sequences),
        count(skipped),
        count(sounds),
        count(finished),
        count(births),
        count(&numbers.same),
        count(&numbers.near)
    );
    assert!(count(meshes) > 300 && count(with_sequences) > 100 && count(sounds) > 500 && count(finished) > 100);
    assert!(count(births) > 1000);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn meshes_move_as_in_the_game() {
    run_all(false);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn meshes_with_rare_things_move_as_in_the_game() {
    run_all(true);
}
