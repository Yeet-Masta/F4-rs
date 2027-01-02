//! What the particles of all meshes need.

use std::{collections::BTreeMap, sync::Mutex};

use f4_formats::nif::{Block, Link, Nif, particles::MeshEmitter};
use f4_oracle::data::check_archived;

/// What particles in meshes have that we do not do, by what a block says.
fn is_left_out(mesh: &Nif, block: &Block) -> Option<&'static str> {
    let has_bones = |link: &Link| mesh.get(*link).and_then(Block::shape).is_some_and(|it| it.geometry.skin.0.is_some());
    let makes_others = match block {
        Block::NiPSysAgeDeathModifier(block) => block.spawn,
        Block::NiPSysPlanarCollider(block) => block.collider.spawn,
        Block::NiPSysSphericalCollider(block) => block.collider.spawn,
        _ => false,
    };
    match block {
        _ if makes_others => Some("particles that make others when they go or hit something"),
        Block::NiPSysMeshEmitter(emitter) => {
            let MeshEmitter { origin, velocity, shapes, .. } = &**emitter;
            match () {
                () if !matches!(origin, 1 | 3) => Some("particles that start at corners or edges"),
                () if *velocity != 0 => Some("particles that do not fly off at a right angle to a surface"),
                () if shapes.iter().any(has_bones) => Some("particles on a skin in their own mesh"),
                () => None,
            }
        }
        _ => None,
    }
}

#[test]
#[ignore = "needs the game's files"]
fn particles_of_meshes_need_nothing_else() {
    let found: Mutex<BTreeMap<String, usize>> = Mutex::default();
    check_archived(".nif", |_, contents| {
        const CLASS: &[u8] = b"NiParticleSystem";
        if !contents.windows(CLASS.len()).any(|bytes| bytes == CLASS) {
            return Ok(());
        }
        let mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        let mut found = found.lock().unwrap();
        for block in &mesh.blocks {
            let kind = block.kind();
            if block.modifier().is_some() || kind.contains("PSys") || kind.contains("ParticleSystem") {
                *found.entry(kind.to_owned()).or_default() += 1;
            }
            if let Some(reason) = is_left_out(&mesh, block) {
                return Err(reason.to_owned());
            }
        }
        Ok(())
    });
    let found = found.into_inner().unwrap();
    println!("{found:#?}");
    assert!(found["NiParticleSystem"] > 1000 && found["BSMasterParticleSystem"] > 100);
}
