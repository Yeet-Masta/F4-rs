//! What saves have of effects.

use std::{
    env,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
};

use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::{FormId, Link, shader::EffectShader};
use f4_oracle::{game::Game, shading::Memory};
use f4_save::{FormNumbers, Part, Reader, Text, Writer};
use f4_scene::effects::{
    Effects, Names, Number, People, cover,
    saved::{
        Animation, Block, Decal, DecalLook, Falling, File, Glow, Ground, Life, Model, OwnLead, SavedEffect,
        SavedEffects, SavedLead, SkinDecal, Sticking, Summoning,
    },
};
use glam::{Mat3, Quat};

use crate::{at, game, nothing, replace_all};

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn saves() -> Vec<Vec<u8>> {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from);
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    assert!(!files.is_empty(), "no saves in {}", folder.display());
    files.iter().map(|path| fs::read(path).unwrap()).collect()
}

#[test]
#[ignore = "needs saves of the game"]
fn effects_of_saves_are_read_and_written_again() {
    let [mut models, mut glows, mut decals] = [0; 3];
    for data in saves() {
        let save = Save::read(&data).unwrap();
        let mut numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        let mut parts = save.first.iter().chain(&save.second).chain(&save.third);
        let part = parts.find(|part| part.number == Part::TemporaryEffects.number()).unwrap();
        let effects = SavedEffects::read(Reader::new(part.contents, &numbers, save.layout)).unwrap();
        let mut writer = Writer::new(&mut numbers);
        effects.write(&mut writer);
        assert!(writer.finish() == part.contents, "other bytes");
        for effect in effects.world.iter().chain(&effects.sticking).chain(&effects.in_menus) {
            assert!(effect.life().number < effects.next_number);
            match effect {
                SavedEffect::Model(_) => models += 1,
                SavedEffect::Glow(_) => glows += 1,
                other => panic!("{other:?} is new: say so in the notes"),
            }
        }
        decals += effects.decals.len();
        assert_eq!(taken_over(&effects.sticking), effects.sticking);
    }
    println!("{models} models, {glows} glows, {decals} decals");
}

/// Everybody has the number of their form.
struct Everybody;

impl Names<FormId> for Everybody {
    fn number(&self, who: FormId) -> FormId {
        who
    }

    fn find(&self, number: FormId) -> Option<FormId> {
        (number != FormId(0)).then_some(number)
    }
}

/// Glows without anything.
struct Plain(EffectShader);

impl People<FormId> for Plain {
    fn can_have_several(&self, _: FormId) -> bool {
        false
    }

    fn shader(&self, _: Link<EffectShader>) -> &EffectShader {
        &self.0
    }
}

/// What is saved again of effects that were taken over from a save.
fn taken_over(saved: &[SavedEffect]) -> Vec<SavedEffect> {
    let mut effects = Effects::<FormId, usize, u8>::default();
    for effect in saved {
        effects.load(effect, None, &Everybody, &Plain(EffectShader::default()));
    }
    let animation = |number: Number| {
        let model = saved.iter().find(|effect| effect.life().number == number.0).unwrap();
        let SavedEffect::Model(model) = model else { panic!("{model:?} has no animations") };
        model.animation.clone()
    };
    let mut again = effects.save(&Everybody, animation);
    for effect in &mut again {
        if let SavedEffect::Glow(glow) = effect {
            // Its textures are not loaded, and all of these were.
            glow.flags |= (cover::Flags::LOADED | cover::Flags::STARTED).bits();
        }
    }
    again
}

/// An effect of each kind, with values that are all different. Nobody and no mesh is there.
fn some_effects(random: &mut Random) -> Vec<SavedEffect> {
    const NOBODY: FormId = FormId(0);
    let mut number = || random.between(-500.0, 500.0);
    let mut life = || Life { lifetime: number(), age: number(), is_begun: number() > 0.0, number: number().to_bits() };
    let lives = [(); 12].map(|()| life());
    let own = || OwnLead { target: NOBODY, shader: NOBODY, art: NOBODY, facing: NOBODY };
    let leads = [SavedLead::Elsewhere, SavedLead::Own(own()), SavedLead::Camera { turns: true, own: own() }];
    let mut leads = leads.into_iter().cycle().skip(random.below(3) as usize);
    let mut sticking = |life: &Life| Sticking {
        life: life.clone(),
        is_over: life.age > 0.0,
        target: NOBODY,
        lead: leads.next().unwrap(),
    };
    let [stuck, model, glow, summoning] = [8, 9, 10, 11].map(|place| sticking(&lives[place]));
    let mut number = || random.between(-500.0, 500.0);
    let animation = || Animation { layout: 68, contents: Block((0..200).collect()) };
    let bytes = |number: f32| number.to_le_bytes();
    let rotation = [0.5, -0.5, 0.5, -0.5];
    let file = File { folder: 1, name: 2, extension: *b"nif\0" };
    let [ground, weapon_blood, decal, skin_decal, burst, debris, falling, other, ..] = lives;
    vec![
        SavedEffect::Ground(Ground {
            life: ground,
            rotation: [(); 4].map(|()| number()),
            place: [(); 3].map(|()| number()),
            mesh: file,
            carrying_node: Text(b"Carrier"[..].into()),
            target: NOBODY,
            cell: NOBODY,
            collision_group: number().to_bits(),
        }),
        SavedEffect::WeaponBlood(weapon_blood),
        SavedEffect::Decal(Decal {
            life: decal,
            cell: NOBODY,
            is_lasting: true,
            textures: Default::default(),
            look: Some(DecalLook {
                rotation,
                place: [(); 3].map(|()| number()),
                on: None,
                size: [(); 3].map(|()| number()),
                quarter: 2,
                stencil: 0x1234,
                alpha: number(),
                multiplies: true,
                uses_normals: false,
                is_first: true,
                touches_camera: false,
                has_depth_shadows: true,
                depth_scale: number(),
                depth_steps: 7,
            }),
        }),
        SavedEffect::SkinDecal(SkinDecal {
            life: skin_decal,
            cell: NOBODY,
            place: [(); 3].map(|()| number()),
            direction: [(); 3].map(|()| number()),
            size: number(),
            projection: rotation,
            body_parts: i32::from_le_bytes(bytes(number())),
            turn: number(),
            quarter: 3,
            texture: None,
            shape: None,
            node: None,
        }),
        SavedEffect::Burst(burst),
        SavedEffect::Debris(debris),
        SavedEffect::Falling(Falling {
            life: falling,
            precipitation: NOBODY,
            fade_time: number(),
            faded: number(),
            appears: true,
        }),
        SavedEffect::Other(other),
        SavedEffect::Sticking(stuck),
        SavedEffect::Model(Model { sticking: model, art: NOBODY, animation: animation(), flags: 0xb }),
        SavedEffect::Glow(Glow {
            sticking: glow,
            progress: number(),
            strength: number(),
            scale: number(),
            seen_for: number(),
            flags: 0x45,
            worn: NOBODY,
            shader: NOBODY,
            covered_by: 9,
        }),
        SavedEffect::Summoning(Summoning {
            sticking: summoning,
            art: NOBODY,
            is_complete: true,
            place: [(); 3].map(|()| number()),
            animation: animation(),
        }),
    ]
}

/// The version of the layout that the last versions of the game write.
const LATEST: u8 = 68;

/// A `BGSLoadFormBuffer` of the game that reads some bytes.
fn load_buffer(game: &Game, data: &[u8]) -> Box<Memory> {
    let mut memory = Memory::new();
    // SAFETY: the constructor fills an object that is large enough.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4012_3f00)(&raw mut *memory);
    }
    memory.set(0x08, data.as_ptr());
    memory.set(0x20, data.len() as u32);
    memory.set(0x4b, LATEST);
    memory
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_reads_all_kinds_of_effects() {
    /// Where a buffer has its position.
    const POSITION: usize = 0x24;
    /// The places of `GetType` and `LoadGame` in the table of virtual functions of a `BSTempEffect`.
    const KIND: usize = 0x178 / 8;
    const LOAD: usize = 0x188 / 8;
    let mut game = game();
    // `pSaveLoadGame`, with the version of the layout.
    let mut save = Memory::new();
    // SAFETY: the constructor fills an object that is large enough, and it stays as long as it is used.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_40cd_b990)(&raw const *save);
        game.global::<*const Memory>(0x1_45a7_3360).write(&raw const *save);
    }
    save.set(0x364, LATEST);
    // Meshes that bend with the land listen to where the player is put, and `InitializeModel` loads them.
    let functions = [0x1_4073_d4e0, 0x1_4073_bb00].map(|address| (address, nothing as *const c_void));
    // SAFETY: the arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(3);
    for _ in 0..50 {
        for (kind, ours) in some_effects(&mut random).into_iter().enumerate() {
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            let effects = SavedEffects {
                decals: Vec::new(),
                decal_nodes: Vec::new(),
                next_number: 1,
                world: vec![ours.clone()],
                sticking: Vec::new(),
                in_menus: Vec::new(),
            };
            effects.write(&mut writer);
            let data = writer.finish();
            // Two empty lists, the next number, the length of the first list and the kind stand in front of it, and two
            // empty lists behind it.
            let data = &data[1 + 1 + 4 + 1 + 4..data.len() - 2];
            let buffer = load_buffer(&game, data);
            // SAFETY: the signatures of `CreateEffectForLoadGame` and of the virtual functions.
            let theirs = unsafe {
                let create = game.function::<unsafe extern "win64" fn(u32) -> usize>(0x1_4072_e7c0);
                let effect = create(kind as u32);
                assert_ne!(effect, 0, "the game cannot load kind {kind}");
                let functions = *(effect as *const *const usize);
                let kind_of = game.function::<unsafe extern "win64" fn(usize) -> u32>(functions.add(KIND).read());
                let load = game.function::<unsafe extern "win64" fn(usize, usize)>(functions.add(LOAD).read());
                let their_kind = kind_of(effect);
                // What has only a clock comes back as an effect of no kind.
                assert_eq!(their_kind, if [1, 4, 5].contains(&kind) { 7 } else { kind as u32 });
                load(effect, buffer.address());
                effect
            };
            assert_eq!(buffer.get::<u32>(POSITION) as usize, data.len(), "{ours:?}");
            compare(theirs, &ours);
        }
    }
    // SAFETY: nothing is loaded any more.
    unsafe { game.global::<usize>(0x1_45a7_3360).write(0) };
}

fn compare(theirs: usize, ours: &SavedEffect) {
    let life = ours.life();
    assert_eq!((at::<f32>(theirs, 0x10), at::<f32>(theirs, 0x20)), (life.lifetime, life.age));
    assert_eq!(at::<u32>(theirs, 0x28), life.number);
    // The original does not take over that a decal on a body was begun.
    if !matches!(ours, SavedEffect::SkinDecal(_)) {
        assert_eq!(at::<bool>(theirs, 0x24), life.is_begun);
    }
    let stuck = |sticking: &Sticking| {
        assert_eq!(at::<bool>(theirs, 0x40), sticking.is_over);
        let has_lead = sticking.lead != SavedLead::Elsewhere;
        assert_eq!(at::<bool>(theirs, 0x41), has_lead);
        let lead = at::<usize>(theirs, 0x30);
        assert_eq!(lead != 0, has_lead);
        if let SavedLead::Camera { turns, .. } = sticking.lead {
            assert_eq!(at::<bool>(lead, 0x28), turns);
        }
    };
    match ours {
        SavedEffect::WeaponBlood(_) | SavedEffect::Burst(_) | SavedEffect::Debris(_) | SavedEffect::Other(_) => {}
        // Without a cell, nothing is left of it.
        SavedEffect::Decal(decal) => assert_eq!(at::<bool>(theirs, 0x30), decal.is_lasting),
        SavedEffect::Ground(ground) => {
            assert_eq!(at::<[f32; 4]>(theirs, 0x38), ground.rotation);
            assert_eq!(at::<[f32; 3]>(theirs, 0x48), ground.place);
            assert_eq!(at::<[u32; 2]>(theirs, 0x90), [ground.mesh.folder, ground.mesh.name]);
            assert_eq!(at::<[u8; 4]>(theirs, 0x98), ground.mesh.extension);
            assert_eq!(at::<u32>(theirs, 0xa8), ground.collision_group);
        }
        SavedEffect::SkinDecal(decal) => {
            assert_eq!(at::<[f32; 3]>(theirs, 0xa0), decal.place);
            assert_eq!(at::<[f32; 3]>(theirs, 0xac), decal.direction);
            assert_eq!(at::<f32>(theirs, 0xb8), decal.size);
            assert_eq!(at::<i32>(theirs, 0xc0), decal.body_parts);
            assert_eq!(at::<f32>(theirs, 0xc4), decal.turn);
            assert_eq!(at::<u8>(theirs, 0xc8), decal.quarter);
            let rotation = Mat3::from_cols(at(theirs, 0x70), at(theirs, 0x80), at(theirs, 0x90));
            let [w, x, y, z] = decal.projection;
            assert!(rotation.abs_diff_eq(Mat3::from_quat(Quat::from_xyzw(x, y, z, w)), 1e-6), "{rotation}");
        }
        SavedEffect::Falling(falling) => {
            assert_eq!(at::<[f32; 2]>(theirs, 0x40), [falling.fade_time, falling.faded]);
            assert_eq!(at::<bool>(theirs, 0x48), falling.appears);
        }
        SavedEffect::Sticking(sticking) => stuck(sticking),
        SavedEffect::Model(model) => {
            stuck(&model.sticking);
            assert_eq!(at::<u32>(theirs, 0xd0), model.flags);
        }
        SavedEffect::Glow(glow) => {
            stuck(&glow.sticking);
            assert_eq!(at::<[f32; 4]>(theirs, 0x108), [glow.progress, glow.strength, glow.scale, glow.seen_for]);
            assert_eq!(at::<[u32; 2]>(theirs, 0x118), [glow.flags, glow.covered_by]);
        }
        SavedEffect::Summoning(summoning) => stuck(&summoning.sticking),
    }
}
