//! Models that hang on somebody: all that the owner's records have.

use std::{cell::RefCell, collections::BTreeSet};

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{Block, Nif};
use f4_forms::effect::ArtObject;
use f4_oracle::data::{archives, path_of};
use f4_scene::{
    effects::{
        attach::Found,
        draw::puppet::{Holder, NoGraph, OnStage, Puppet},
        model::{Motion, SEQUENCE, Stage},
    },
    mesh,
};
use glam::{Mat3, Vec3};

use crate::{read, records};

/// Somebody who has every bone that a model asks for. Each is somewhere else.
struct Everybody {
    asked: RefCell<Vec<Name>>,
}

impl Everybody {
    const ROOT: Transform =
        Transform { rotation: Mat3::IDENTITY, translation: Vec3::new(-5000.0, 300.0, 20.0), scale: 1.0 };
}

impl Holder for Everybody {
    fn find(&self, name: &Name) -> Found {
        let mut asked = self.asked.borrow_mut();
        if !asked.contains(name) {
            asked.push(*name);
        }
        Found::Node
    }

    fn place(&self, bone: Option<&Name>) -> Option<Transform> {
        let Some(bone) = bone else { return Some(Self::ROOT) };
        let number = self.asked.borrow().iter().position(|asked| asked == bone)?;
        let rotation = Mat3::from_rotation_z(number as f32);
        Some(Transform { rotation, translation: Vec3::splat(1000.0 * (number + 1) as f32), scale: 1.5 })
    }
}

/// The models of all art objects, by their paths in small letters.
fn models() -> Vec<(String, Nif)> {
    let paths: BTreeSet<_> = records::<ArtObject>()
        .iter()
        .filter_map(|(version, data)| read::<ArtObject>(*version, data).model.model.path)
        .map(|path| format!("meshes\\{}", path.to_ascii_lowercase().replace('/', "\\")))
        .collect();
    let mut found = Vec::new();
    for (_, archive) in archives() {
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase().replace('/', "\\");
            if paths.contains(&path) {
                found.push((path, Nif::read(&archive.read(entry).unwrap()).unwrap()));
            }
        }
    }
    found
}

#[test]
#[ignore = "needs the game's plugins and meshes"]
fn all_models_hang_on_somebody() {
    const LEAST: usize = 100;
    let models = models();
    let (mut on_bones, mut shapes) = (0, 0);
    for (path, mesh) in &models {
        // As in a cell, where nothing was taken apart.
        let free: BTreeSet<_> = mesh::parts(mesh).iter().map(|part| part.block).collect();
        let mut puppet = Puppet::<NoGraph>::new(mesh.clone(), None);
        let body = Everybody { asked: RefCell::default() };
        let mut stage = OnStage { puppet: Some(&mut puppet), holder: Some(&body) };
        stage.start(1.0, 0.0);
        assert!(stage.attach());
        let motion = stage.animate(0.0);
        // None of the owner's has the sequence. The next test gives it to them.
        assert_eq!(motion, Motion::Graph, "{path}");
        let before = puppet.drawn(Some(&body), &Transform::IDENTITY);
        for drawn in &before {
            let place = drawn.origin * drawn.place.in_mesh();
            assert!(place.translation.is_finite() && place.scale.is_finite(), "{path}");
            assert!(drawn.bones.iter().all(|bone| bone.translation.is_finite()), "{path}");
            on_bones += usize::from(drawn.origin != Everybody::ROOT);
        }
        shapes += before.len();
        // Each shape is there once, wherever its part went. Animations can show what the file hides, or hide it.
        let blocks: BTreeSet<_> = before.iter().map(|drawn| drawn.block).collect();
        assert_eq!(blocks.len(), before.len(), "{path}");
        if puppet.changes().is_empty() {
            assert_eq!(blocks, free, "{path}");
        }
    }
    println!("{} models with {shapes} shapes, {on_bones} on bones", models.len());
    assert!(models.len() > LEAST && on_bones > LEAST);
}

/// The mesh as often as it has sequences. Each time another has the name that the game starts. This gives what that one
/// does at its end as well.
fn with_sequences(mesh: &Nif) -> impl Iterator<Item = (Nif, u32)> {
    mesh.blocks.iter().enumerate().filter_map(|(number, block)| {
        let Block::NiControllerSequence(sequence) = block else { return None };
        let (mut mesh, mut sequence) = (mesh.clone(), sequence.clone());
        let cycle = sequence.cycle;
        sequence.name = Name::new(SEQUENCE);
        mesh.blocks[number] = Block::NiControllerSequence(sequence);
        Some((mesh, cycle))
    })
}

#[test]
#[ignore = "needs the game's plugins and meshes"]
fn sequences_go_on_at_the_age_of_the_model() {
    const LEAST: usize = 50;
    const AGE: f32 = 0.25;
    /// What a file says of a sequence that repeats.
    const LOOP: u32 = 0;
    let body = Everybody { asked: RefCell::default() };
    let (mut ends, mut repeats, mut moved) = (0, 0, 0);
    let models = models();
    for (path, (mesh, cycle)) in
        models.iter().flat_map(|(path, mesh)| with_sequences(mesh).map(move |found| (path, found)))
    {
        let begun = |age| {
            let mut puppet = Puppet::<NoGraph>::new(mesh.clone(), None);
            OnStage { puppet: Some(&mut puppet), holder: Some(&body) }.start(1.0, age);
            puppet
        };
        let (mut young, old) = (begun(0.0), begun(AGE));
        let looks = |puppet: &Puppet| format!("{:?}", puppet.mesh().blocks);
        let first = looks(&young);
        let motion = OnStage { puppet: Some(&mut young), holder: Some(&body) }.animate(AGE);
        match motion {
            Motion::Ends => ends += 1,
            Motion::Repeats => repeats += 1,
            Motion::Graph => panic!("{path} does not play its sequence"),
        }
        assert_eq!(motion == Motion::Repeats, cycle == LOOP, "{path}");
        // What began at once and got older looks like what begins late.
        assert!(looks(&young) == looks(&old), "{path}");
        moved += usize::from(looks(&young) != first);

        // Once it is stopped, nothing moves any more.
        let mut stage = OnStage { puppet: Some(&mut young), holder: Some(&body) };
        stage.stop_sequence();
        stage.animate(AGE);
        let stopped = looks(&young);
        OnStage { puppet: Some(&mut young), holder: Some(&body) }.animate(AGE);
        assert!(looks(&young) == stopped, "{path}");
    }
    println!("{ends} sequences end and {repeats} repeat; {moved} move something at once");
    assert!(ends + repeats > LEAST && moved > LEAST);
}
