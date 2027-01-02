//! Sequences of parts, such as the one that opens the claw of a robot: played on the whole, they move the same nodes.

use std::{collections::BTreeSet, sync::atomic::Ordering};

use f4_core::random::Random;
use f4_formats::nif::{Block, Nif};
use f4_forms::{
    FormId,
    instance::{Assembly, Attached},
};
use f4_oracle::scenes::SceneObject;
use f4_scene::{
    moving::{Moving, Start},
    parts::{Files, Order, Paint, Thing, Viewer, put_together},
};

use super::{
    Address, MOVES, call,
    original::{self, meshes::controllers},
    read,
    things::{FORMS, Owned, contents, usual_parts},
    whole::{Found, compare, place},
    write,
};

/// Fields of a manager of sequences: its flags, the sequences, and how many there are.
const FLAGS: usize = 0x10;
const SEQUENCES: usize = 0x50;
const COUNT: usize = 0x5a;
/// The flag of one that runs.
const IS_ACTIVE: u16 = 8;

/// Whether the mesh of a part has sequences.
fn has_sequences(mesh: &Nif) -> bool {
    mesh.blocks.iter().any(|block| matches!(block, Block::NiControllerSequence(_)))
}

/// The model of a thing with parts.
fn model(id: FormId) -> Option<String> {
    let weapon = FORMS.weapons.get(id).and_then(|form| form.data.model.model.path.clone());
    let skeleton = || FORMS.get(FORMS.people.get(id)?.data.race?)?.data.skeletons[0].clone();
    weapon.or_else(skeleton).filter(|path| !path.is_empty())
}

fn part_mesh(part: &Attached) -> Option<Nif> {
    Owned.mesh(FORMS.get(part.part)?.data.model.model.path.as_deref()?)
}

/// The sequences of the game, by their name.
fn their_sequences(manager: SceneObject<'_>) -> Vec<SceneObject<'_>> {
    let count: u16 = read(manager.address(), COUNT);
    // SAFETY: a manager has a list of its sequences there.
    (0..usize::from(count)).map(|number| unsafe { manager.at(SEQUENCES).at(number * 8) }).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sequences_of_parts_move_the_same_nodes() {
    let game = original::ready();
    MOVES.store(true, Ordering::Relaxed);
    let mut random = Random::new(9);
    let weapons = FORMS.weapons.iter().map(|form| form.id);
    let all: Vec<FormId> = weapons.chain(FORMS.people.iter().map(|form| form.id)).collect();
    let mut seen = BTreeSet::new();
    let (mut things, mut played, mut moved, mut wrong) = (0, 0, 0, Vec::new());
    for id in all {
        let (Some(path), Some(assembly)) = (model(id), usual_parts(id, &mut random)) else { continue };
        let parts: Vec<_> = assembly.parts.iter().map(|part| part.part.id).collect();
        let moves = assembly.parts.iter().filter_map(part_mesh).any(|mesh| has_sequences(&mesh));
        let Some(file) = contents(&path).filter(|_| moves && seen.insert((path.clone(), parts))) else { continue };
        let assembly = Assembly { parts: assembly.parts, ..Assembly::default() };
        let paint = Paint::default();
        let thing =
            Thing { assembly: &assembly, paint, additions: None, viewer: Viewer::Anybody, order: Order::ThingLast };
        let ours = put_together(Owned.mesh(&path).unwrap(), &thing, &FORMS, &Owned).unwrap();
        let (theirs, _) = original::put_together(&game, &file, &thing, &[]);
        let Found { pairs, .. } = compare(&ours, theirs).unwrap();
        let mut mesh = ours.mesh;
        let mut moving = Moving::new(&mesh);
        let manager = controllers(theirs).find(|controller| controller.is("NiControllerManager"));
        let sequences = manager.map(their_sequences).unwrap_or_default();
        let names: Vec<String> = sequences.iter().map(|sequence| sequence.name()).collect();
        let about = format!("{id} {path}");
        assert!(
            moving
                .sequences()
                .iter()
                .map(|sequence| sequence.name.to_lowercase())
                .eq(names.iter().map(|name| name.to_lowercase())),
            "{about}: {names:?}"
        );
        let Some(manager) = manager else { continue };
        things += 1;
        write(manager.address(), FLAGS, read::<u16>(manager.address(), FLAGS) | IS_ACTIVE);
        let mut now = 1.0;
        for (number, sequence) in sequences.iter().enumerate() {
            assert!(moving.start(number, &Start::default()), "{about}");
            // `NiControllerSequence::Activate`, and below `Deactivate`.
            call!(
                game,
                0x1_41c1_5670,
                fn(Address, i8, bool, f32, f32, Address, bool) -> bool,
                sequence.address(),
                0,
                true,
                1.0,
                0.0,
                0,
                false
            );
            for _ in 0..3 {
                now += 0.05 + random.unit() * 0.4;
                let changes = moving.update(now);
                changes.iter().for_each(|change| change.place(&mut mesh));
                moved += changes.len();
                theirs.update(Some(now));
                for &(block, object) in &pairs {
                    let ours = mesh.blocks[block].placed().unwrap();
                    let game = place(object);
                    let is_same = ours.transform.translation.abs_diff_eq(game.translation, 2e-3)
                        && ours.transform.rotation.abs_diff_eq(game.rotation, 1e-4)
                        && (ours.transform.scale - game.scale).abs() < 1e-4;
                    if !is_same {
                        wrong.push(format!(
                            "{about} {}: {} {:?} {game:?}",
                            names[number], ours.object.name, ours.transform
                        ));
                    }
                }
            }
            moving.stop(number, 0.0);
            call!(game, 0x1_41c1_57b0, fn(Address, f32, bool) -> bool, sequence.address(), 0.0, false);
            played += 1;
        }
    }
    MOVES.store(false, Ordering::Relaxed);
    println!("{things} things, {played} sequences, {moved} changes, {} are wrong", wrong.len());
    assert!(wrong.is_empty(), "{:#?}", &wrong[..wrong.len().min(8)]);
    assert!(played > 50 && moved > 500, "{played} {moved}");
}
