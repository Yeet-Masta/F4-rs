//! Glows on somebody: what their records say, and on which shapes they are.

use std::{collections::HashMap, ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_formats::nif::{Block, Link, Nif};
use f4_forms::{FormType, shader::EffectShader};
use f4_oracle::{
    data::{archives, path_of},
    game::game,
    shading::Memory,
};
use f4_render::{Features, mark_pass::glow::Kind};
use f4_scene::{effects::draw::glow, temporary::glow::Shine};

use crate::{read, records};

extern "win64" fn nothing() -> usize {
    0
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn glows_look_as_their_records_say() {
    /// `TESEffectShader::ResetEffectShaderData`
    const RESET: usize = 0x1_4031_16d0;
    let records = records::<EffectShader>();
    let mut game = game();
    // SAFETY: `BGSAudio::GetSoundDescriptor` and `BSTextureDB::GetDBID`, whose arguments are not used.
    unsafe {
        for address in [0x1_4082_f6b0, 0x1_41c9_6fb0] {
            game.replace(address, nothing as *const c_void);
        }
    }
    let mut kinds = Kind::empty();
    for (version, data) in &records {
        let form = game.load_form(EffectShader::TAG, *version, data);
        let theirs = Memory::new();
        // SAFETY: the signature of the function, which takes no textures and no object here.
        unsafe {
            type Reset = unsafe extern "win64" fn(usize, *const Memory, usize, usize, usize, usize);
            game.function::<Reset>(RESET)(form.address, &raw const *theirs, 0, 0, 0, 0);
        }
        let shader = read::<EffectShader>(*version, data);
        let look = glow::look(&shader, &Shine::default());
        assert_eq!((look.uv_scale.to_array(), look.edge_falloff), (theirs.get(0x60), theirs.get(0x68)));
        let blend = look.blend.map(|blend| [blend.source, blend.destination]);
        assert_eq!(blend, Some(theirs.get::<[u32; 2]>(0x70)));
        let flags = [
            Kind::PALETTE_COLOR,
            Kind::PALETTE_ALPHA,
            Kind::IGNORES_ALPHA,
            Kind::PROJECTS_TEXTURE,
            Kind::IGNORES_HOLES,
            Kind::IS_LIT,
            Kind::HAS_ALPHA,
        ];
        assert_eq!(flags.map(|kind| u8::from(look.kind.contains(kind))), theirs.get::<[u8; 7]>(0x7d));
        kinds |= look.kind;
    }
    println!("{} records with {kinds:?}", records.len());
    assert!(records.len() > 40);
}

/// The shapes that got a glow.
static GLOWING: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Stands for `BSShaderProperty::SetEffectShaderData`.
extern "win64" fn take_glow(property: usize, _: usize) {
    GLOWING.lock().unwrap().push(property);
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn glows_are_on_the_same_shapes() {
    /// `TESEffectShader::StartEffectShader`
    const START: usize = 0x1_4031_1af0;
    const PUT_ON: usize = 0x1_401d_1df0;
    /// The tables of `BSLightingShaderProperty` and of `BSEffectShaderProperty`.
    const PROPERTIES: [usize; 2] = [0x1_4308_59f8, 0x1_4308_57c8];
    /// `MagicNodeFilterFunction`, and `CombinedNodeFilterFunction`, which leaves out weapons too.
    const FILTERS: [usize; 2] = [0x1_40c8_1f00, 0x1_40c8_1f30];
    const ROUNDS: usize = 10;
    const LEAST: usize = 1000;
    let wanted = |class: &str| matches!(class, "NiNode" | "BSFadeNode" | "BSTriShape");
    let mut random = Random::new(2);
    let mut game = game();
    // SAFETY: the signature is the same. The other one is `WeaponUtils::InitializeArrays`, which fills the names of bones.
    unsafe {
        game.replace(PUT_ON, take_glow as *const c_void);
        game.function::<unsafe extern "win64" fn()>(0x1_4035_9f00)();
    }
    // People, creatures, what they wear and hold: the same each time, whatever else is there.
    let archive = archives().into_iter().find(|(path, _)| path.ends_with("Fallout4 - Meshes.ba2")).unwrap().1;
    let folders = ["meshes\\actors\\", "meshes\\armor\\", "meshes\\clothes\\", "meshes\\weapons\\"];
    let is_wanted = |path: &str| path.ends_with(".nif") && folders.iter().any(|folder| path.starts_with(folder));
    let (mut glowing, mut others, mut files) = (0, 0, 0);
    for entry in archive.entries().iter().filter(|entry| is_wanted(&path_of(entry).to_ascii_lowercase())).step_by(7) {
        let file = archive.read(entry).unwrap();
        let mesh = Nif::read(&file).unwrap();
        let root = mesh.roots[0];
        if !mesh.get(root).is_some_and(|root| wanted(root.kind())) {
            continue;
        }
        // The game does not skip what comes after some other classes here.
        let is_plain = |block: &Block| wanted(block.kind()) || block.shape().is_none();
        if !mesh.blocks.iter().all(is_plain) {
            continue;
        }
        let scene = game.load_scene(file, wanted);
        let blocks = in_order(&mesh, root, &wanted);
        let objects = scene.all();
        assert_eq!(objects.len(), blocks.len(), "{}", path_of(entry));
        files += 1;
        for is_person in [true, false].into_iter().cycle().take(ROUNDS) {
            let choices = EffectShader::SKIN_ONLY | EffectShader::NO_WEAPONS;
            let shader = EffectShader { flags: random.number() & choices, ..EffectShader::default() };
            // Each shape gets a made-up look, some with a shader that has no glows.
            let mut looks = HashMap::new();
            let mut properties = Vec::new();
            for (object, &block) in objects.iter().zip(&blocks) {
                if mesh.blocks[block].shape().is_none() {
                    continue;
                }
                let is_surface = random.below(5) != 0;
                let mut features = Features::empty();
                for feature in
                    [Features::FACE, Features::SKIN_TINT, Features::REFRACTION, Features::TEMPORARY_REFRACTION]
                {
                    features.set(feature, random.below(5) == 0);
                }
                let mut property = Memory::new();
                property.set(0, PROPERTIES[usize::from(!is_surface)]);
                property.set(0x30, features.bits());
                // SAFETY: a shape has its property there.
                unsafe { object.set(0x138, property.address()) };
                looks.insert(block, is_surface.then_some(features));
                properties.push((property, block));
            }
            let mut form = Memory::new();
            form.set(0xe8, shader.flags);
            let mut data = Memory::new();
            let leaves_out_weapons = shader.flags & EffectShader::NO_WEAPONS != 0;
            data.set(0x8, if is_person { FILTERS[usize::from(leaves_out_weapons)] } else { 0 });
            GLOWING.lock().unwrap().clear();
            // SAFETY: the signature of the function, whose objects have all that it reads.
            unsafe {
                type Start = unsafe extern "win64" fn(*const Memory, usize, *const Memory, bool) -> u32;
                let count = game.function::<Start>(START)(&raw const *form, scene.address(), &raw const *data, false);
                assert_eq!(count as usize, GLOWING.lock().unwrap().len());
                objects.iter().zip(&blocks).for_each(|(object, &block)| {
                    if mesh.blocks[block].shape().is_some() {
                        object.set(0x138, 0_usize);
                    }
                });
            }
            let block_of = |address: &usize| {
                properties.iter().find(|(property, _)| property.address() == *address).map(|(_, block)| *block).unwrap()
            };
            let theirs: Vec<_> = GLOWING.lock().unwrap().iter().map(block_of).collect();
            let ours = glow::shapes(&mesh, root, &shader, is_person, |block| looks.get(&block).copied().flatten());
            assert_eq!(ours, theirs, "{} with {:#x}", path_of(entry), shader.flags);
            glowing += ours.len();
            others += looks.len() - ours.len();
        }
    }
    println!("{glowing} shapes glow and {others} do not, in {files} meshes");
    assert!(glowing > LEAST && others > LEAST);
}

/// The blocks of a mesh in the order in which the scene of the game has them.
fn in_order(mesh: &Nif, link: Link, wanted: &impl Fn(&str) -> bool) -> Vec<usize> {
    let Some((number, block)) = link.0.and_then(|number| Some((number, mesh.get(link)?))) else { return Vec::new() };
    if !wanted(block.kind()) {
        return Vec::new();
    }
    let children = block.node().map(|node| node.children.as_slice()).unwrap_or_default();
    [number].into_iter().chain(children.iter().flat_map(|&child| in_order(mesh, child, wanted))).collect()
}
