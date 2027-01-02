use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
};
use f4_formats::nif::{
    Block, Link as Child, Nif,
    animation::{Controller, ControllerManager, NamedObject, ObjectNames, Sequence, SequenceItem},
    object::{ConnectNames, ConnectPoint, ConnectPoints, Node, Object, Placed, Text},
    shape::{Geometry, Skin, SkinBones, TriShape, VertexLayout},
};
use f4_forms::{FormId, Forms, Link, instance::Attached};
use glam::{Quat, Vec3};

use super::*;
use crate::{
    mesh::extra::find,
    testing::{forms, record},
};

/// A node whose place is this far along the first axis.
fn node(name: &str, x: f32, children: &[usize], extra: &[usize]) -> Block {
    let links = |blocks: &[usize]| blocks.iter().map(|&block| Child(Some(block))).collect();
    let object = Object { name: Name::new(name), extra_data: links(extra), controller: Child(None) };
    let transform = Transform { translation: Vec3::X * x, ..Transform::IDENTITY };
    let placed = Placed { object, flags: 0, transform, collision: Child(None) };
    Block::NiNode(Box::new(Node { placed, children: links(children) }))
}

/// Places, each with its node, its name and how far it is along the first axis.
fn places(all: &[(&str, &str, f32)]) -> Block {
    let point = |&(parent, name, x): &(&str, &str, f32)| ConnectPoint {
        parent: Text(parent.into()),
        name: Text(name.into()),
        rotation: Quat::IDENTITY,
        translation: Vec3::X * x,
        scale: 2.0,
    };
    let points = all.iter().map(point).collect();
    Block::BSConnectPointParents(Box::new(ConnectPoints { name: Name::new("CPA"), points }))
}

fn belongs(skinned: bool, names: &[&str]) -> Block {
    let points = names.iter().map(|&name| Text(name.into())).collect();
    Block::BSConnectPointChildren(Box::new(ConnectNames { name: Name::new("CPT"), skinned, points }))
}

fn mesh(blocks: Vec<Block>) -> Nif {
    Nif { blocks, roots: vec![Child(Some(0))] }
}

/// Meshes by their path.
struct Made(Vec<(&'static str, Nif)>);

impl Files for Made {
    fn mesh(&self, path: &str) -> Option<Nif> {
        self.0.iter().find(|(name, _)| *name == path).map(|(_, mesh)| mesh.clone())
    }

    fn has_mesh(&self, path: &str) -> bool {
        self.mesh(path).is_some()
    }

    fn has_material(&self, _: &str) -> bool {
        true
    }
}

fn two_parts() -> Forms {
    forms(&[
        record("OMOD", 0x801, 0, &[("MODL", b"barrel.nif\0")]),
        record("OMOD", 0x802, 0, &[("MODL", b"muzzle.nif\0")]),
    ])
}

fn assembly(parts: &[(u32, u8)]) -> Assembly {
    let attached = |&(part, index)| Attached { part: Link::new(FormId(part)), index, rank: 1, is_disabled: false };
    Assembly { parts: parts.iter().map(attached).collect(), ..Assembly::default() }
}

fn whole(base: Nif, parts: &[(u32, u8)], viewer: Viewer, files: &Made) -> Whole {
    let assembly = assembly(parts);
    let thing =
        Thing { assembly: &assembly, paint: Paint::default(), additions: None, viewer, order: Order::ThingLast };
    put_together(base, &thing, &two_parts(), files).unwrap()
}

/// How far an object is from the root along the first axis.
fn x_of(whole: &Whole, name: &str) -> Option<f32> {
    let object = find(&whole.mesh, whole.mesh.roots[0].0.unwrap(), Name::new(name))?;
    Some(crate::mesh::places(&whole.mesh, &Transform::IDENTITY)[object]?.translation.x)
}

fn gun() -> Nif {
    mesh(vec![node("Gun", 0.0, &[1], &[2]), node("Body", 1.0, &[], &[]), places(&[("Body", "P-Barrel", 10.0)])])
}

fn barrel() -> Nif {
    mesh(vec![
        node("Barrel", 500.0, &[1], &[2, 3]),
        node("End", 5.0, &[], &[]),
        places(&[("End", "P-Muzzle", 1.0)]),
        belongs(false, &["C-Barrel"]),
    ])
}

fn muzzle_part() -> Nif {
    mesh(vec![node("Muzzle", 0.0, &[1], &[2]), node("Flash", 1.0, &[], &[]), belongs(false, &["C-Muzzle"])])
}

#[test]
fn parts_hang_on_parts_in_any_order() {
    let files = Made(vec![("barrel.nif", barrel()), ("muzzle.nif", muzzle_part())]);
    for parts in [[(0x801, 0), (0x802, 0)], [(0x802, 0), (0x801, 0)]] {
        let whole = whole(gun(), &parts, Viewer::Anybody, &files);
        assert!(whole.pieces.iter().all(|piece| piece.is_attached));
        // The body is at 1 and the barrel 10 further, in twice the size: its end is at 11 + 2 * 5, and the muzzle one
        // further in that size. What is on it is four times as large.
        assert_eq!(x_of(&whole, "P-Barrel"), Some(11.0));
        assert_eq!(x_of(&whole, "P-Muzzle"), Some(23.0));
        assert_eq!(x_of(&whole, "Flash"), Some(27.0));
    }
}

#[test]
fn parts_without_a_place_are_not_seen() {
    let files = Made(vec![("muzzle.nif", muzzle_part())]);
    let whole = whole(gun(), &[(0x801, 0), (0x802, 0)], Viewer::Anybody, &files);
    // The first one has no mesh at all.
    assert_eq!(whole.pieces.len(), 1);
    assert!(!whole.pieces[0].is_attached);
    assert_eq!(x_of(&whole, "Flash"), None);
}

#[test]
fn numbers_choose_among_places_of_a_kind() {
    let base = || {
        mesh(vec![
            node("Robot", 0.0, &[], &[1]),
            places(&[("", "P-Arm|0", 1.0), ("", "P-Arm|1", 2.0), ("", "P-Arm|2", 3.0)]),
        ])
    };
    let arm =
        mesh(vec![node("Arm", 0.0, &[1], &[2]), node("Hand|0", 0.5, &[], &[]), belongs(false, &["C-Leg", "C-Arm"])]);
    let files = Made(vec![("barrel.nif", arm)]);
    let whole = whole(base(), &[(0x801, 0), (0x801, 2)], Viewer::Anybody, &files);
    assert_eq!((x_of(&whole, "Hand|0"), x_of(&whole, "Hand|2")), (Some(2.0), Some(4.0)));
    assert_eq!(x_of(&whole, "P-Arm|1"), None);
}

#[test]
fn capitals_do_not_matter() {
    let base = mesh(vec![node("Gun", 0.0, &[], &[1]), places(&[("", "p-BARREL", 4.0)])]);
    let files = Made(vec![("barrel.nif", barrel())]);
    let whole = whole(base, &[(0x801, 0)], Viewer::Anybody, &files);
    assert!(whole.pieces[0].is_attached);
}

#[test]
fn who_is_near_sees_finer_parts() {
    let named = |name: &'static str| mesh(vec![node(name, 0.0, &[], &[1]), belongs(false, &["C-Barrel"])]);
    let all = ["barrel.nif", "barrel_1.nif", "barrel_1st.nif"];
    let seen = |viewer, count: usize| {
        let files = Made(all[..count].iter().map(|&path| (path, named(path))).collect());
        seen_by("barrel.nif", viewer, &files)
    };
    assert_eq!(seen(Viewer::Anybody, 3), "barrel.nif");
    assert_eq!(seen(Viewer::Player, 3), "barrel_1.nif");
    assert_eq!(seen(Viewer::PlayersEyes, 3), "barrel_1st.nif");
    assert_eq!(seen(Viewer::PlayersEyes, 2), "barrel_1.nif");
    assert_eq!(seen(Viewer::PlayersEyes, 1), "barrel.nif");
}

/// Two parts that each have the place for the other one. The original never comes to an end with them if one hangs on
/// the other already.
#[test]
fn nothing_hangs_on_itself() {
    let part = |own: &str, other: &str| {
        mesh(vec![node(own, 0.0, &[], &[1, 2]), places(&[("", other, 1.0)]), belongs(false, &[&own.replace('P', "C")])])
    };
    let files = Made(vec![("barrel.nif", part("P-A", "P-B")), ("muzzle.nif", part("P-B", "P-A"))]);
    let whole = whole(gun(), &[(0x801, 0), (0x802, 0)], Viewer::Anybody, &files);
    assert_eq!(whole.pieces.iter().map(|piece| piece.is_attached).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn bones_of_the_whole_move_what_a_part_has_on_its_own() {
    let skin = Skin {
        skeleton: Child(Some(0)),
        data: Child(Some(5)),
        bones: vec![Child(Some(2)), Child(Some(3)), Child(Some(8))],
        scales: Vec::new(),
    };
    let Block::NiNode(mut plate) = node("Plate", 9.0, &[], &[]) else { unreachable!() };
    let placed = std::mem::replace(&mut plate.placed.transform, Transform::IDENTITY);
    let geometry = Geometry {
        placed: Placed { transform: placed, ..plate.placed },
        bound: Sphere::default(),
        skin: Child(Some(4)),
        shader: Child(None),
        alpha: Child(None),
        layout: VertexLayout { bits: 0 },
    };
    let shape = TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles: Vec::new() };
    let mut flap = node("Flap", 60.0, &[], &[]);
    flap.placed_mut().unwrap().flags = 1;
    let part = mesh(vec![
        node("Armor", 0.0, &[1, 2, 3], &[6]),
        Block::BSTriShape(Box::new(shape)),
        node("Body", 50.0, &[7], &[]),
        flap,
        Block::BSSkinInstance(Box::new(skin)),
        Block::BSSkinBoneData(Box::new(SkinBones { bones: Vec::new() })),
        belongs(true, &["C-Barrel"]),
        node("Lamp", 3.0, &[], &[]),
        node("Loose", 7.0, &[], &[]),
    ]);
    let files = Made(vec![("barrel.nif", part)]);
    let whole = whole(gun(), &[(0x801, 0)], Viewer::Anybody, &files);
    let root = whole.mesh.roots[0].0.unwrap();
    let find = |name| find(&whole.mesh, root, Name::new(name)).unwrap();
    let plate = whole.mesh.blocks[find("Plate")].shape().unwrap();
    assert_eq!(plate.geometry.placed.transform, Transform::IDENTITY);
    let Some(Block::BSSkinInstance(skin)) = whole.mesh.get(plate.geometry.skin) else { panic!("no skin") };
    // The body is that of the gun. The flap comes with the part, and is not hidden any more. What hung on nothing hangs on
    // the gun now.
    assert_eq!(skin.bones, [Child(Some(1)), Child(Some(find("Flap"))), Child(Some(find("Loose")))]);
    assert_eq!(whole.mesh.blocks[find("Flap")].placed().unwrap().flags, 0);
    assert_eq!(skin.skeleton, Child(Some(root)));
    // The lamp hangs on the body of the gun now, which is at 1.
    assert_eq!(x_of(&whole, "Lamp"), Some(4.0));
}

/// A mesh with one sequence, whose manager is the second block from the end.
fn with_sequence(mut mesh: Nif, name: &str, ends: f32) -> Nif {
    let manager = mesh.blocks.len();
    let controller = Controller {
        next: Child(None),
        flags: 0,
        frequency: 1.0,
        phase: 0.0,
        start: 0.0,
        end: 0.0,
        target: Child(Some(0)),
    };
    mesh.blocks.push(Block::NiControllerManager(Box::new(ControllerManager {
        controller,
        cumulative: false,
        sequences: vec![Child(Some(manager + 1))],
        names: Child(None),
    })));
    mesh.blocks.push(Block::NiControllerSequence(Box::new(Sequence {
        name: Name::new(name),
        grow_by: 0,
        items: Vec::new(),
        weight: 1.0,
        text_keys: Child(None),
        cycle: 0,
        frequency: 1.0,
        start: 0.0,
        end: ends,
        manager: Child(Some(manager)),
        root: Name::new(""),
        notes: Vec::new(),
    })));
    mesh.blocks[0].placed_mut().unwrap().object.controller = Child(Some(manager));
    mesh
}

#[test]
fn sequences_of_parts_belong_to_the_whole() {
    let files = Made(vec![
        ("barrel.nif", with_sequence(barrel(), "Reload", 2.0)),
        ("muzzle.nif", with_sequence(muzzle_part(), "Fire", 3.0)),
    ]);
    let bases = [
        (gun(), &["Reload", "Fire"][..]),
        (with_sequence(gun(), "Reload", 1.0), &["Reload", "Reload", "Fire"]),
        (with_sequence(gun(), "Idle", 1.0), &["Idle", "Reload", "Fire"]),
    ];
    for (base, names) in bases {
        let whole = whole(base, &[(0x801, 0), (0x802, 0)], Viewer::Anybody, &files);
        let root = whole.mesh.roots[0].0.unwrap();
        let controller = whole.mesh.blocks[root].placed().unwrap().object.controller;
        let Some(Block::NiControllerManager(manager)) = whole.mesh.get(controller) else { panic!("no manager") };
        let sequences = manager.sequences.iter().filter_map(|&link| match whole.mesh.get(link) {
            Some(Block::NiControllerSequence(sequence)) => Some((&*sequence.name, sequence.end)),
            _ => None,
        });
        let sequences: Vec<_> = sequences.collect();
        assert!(sequences.iter().map(|(name, _)| *name).eq(names.iter().copied()), "{sequences:?}");
        // That of the barrel counts, and not the one of the gun.
        let moving = crate::moving::Moving::new(&whole.mesh);
        assert_eq!(moving.find("Reload").map(|number| moving.sequences()[number].end), Some(2.0));
    }
}

/// A mesh with one sequence that moves an object, which the manager of the mesh knows with all others.
fn with_moving(mesh: Nif, name: &str, object: &str) -> Nif {
    let mut mesh = with_sequence(mesh, name, 1.0);
    let named = mesh.blocks.iter().enumerate().filter_map(|(number, block)| {
        Some(NamedObject { name: Text((*block.placed()?.object.name).into()), object: Child(Some(number)) })
    });
    let names = ObjectNames { scene: Child(Some(0)), objects: named.collect() };
    let palette = mesh.blocks.len();
    for block in &mut mesh.blocks {
        match block {
            Block::NiControllerManager(manager) => manager.names = Child(Some(palette)),
            Block::NiControllerSequence(sequence) => sequence.items.push(SequenceItem {
                interpolator: Child(None),
                controller: Child(None),
                priority: 0,
                object: Name::new(object),
                property: Name::new(""),
                controller_kind: Name::new("NiTransformController"),
                controller_id: Name::new(""),
                interpolator_id: Name::new(""),
            }),
            _ => {}
        }
    }
    mesh.blocks.push(Block::NiDefaultAVObjectPalette(Box::new(names)));
    mesh
}

/// The object that a sequence moves, by its name there and by its block.
fn moved_by(whole: &Whole, name: &str) -> Option<(Name, usize)> {
    let sequence = whole.mesh.blocks.iter().find_map(|block| match block {
        Block::NiControllerSequence(sequence) if &*sequence.name == name => Some(sequence),
        _ => None,
    })?;
    let Block::NiControllerManager(manager) = whole.mesh.get(sequence.manager)? else { return None };
    let Block::NiDefaultAVObjectPalette(names) = whole.mesh.get(manager.names)? else { return None };
    let object = sequence.items[0].object;
    // The last one of a name counts, and it is the name in the scene that does.
    let found = names.objects.iter().rfind(|named| {
        whole.mesh.get(named.object).and_then(Block::placed).is_some_and(|placed| placed.object.name == object)
    })?;
    Some((object, found.object.0?))
}

#[test]
fn sequences_of_parts_move_what_the_whole_has_already() {
    let end = |whole: &Whole| find(&whole.mesh, whole.pieces[0].blocks.start, Name::new("End")).unwrap();
    let muzzle = || {
        mesh(vec![node("Muzzle", 0.0, &[1, 2], &[3]), node("Body", 1.0, &[], &[]), node("End", 1.0, &[], &[]), {
            belongs(false, &["C-Muzzle"])
        }])
    };
    let put_together = |moved| {
        let files = Made(vec![("barrel.nif", barrel()), ("muzzle.nif", with_moving(muzzle(), "Fire", moved))]);
        whole(with_moving(gun(), "Idle", "Body"), &[(0x801, 0), (0x802, 0)], Viewer::Anybody, &files)
    };
    // The body of the gun, and not that of the muzzle.
    assert_eq!(moved_by(&put_together("Body"), "Fire"), Some((Name::new("Body"), 1)));
    // The barrel has no sequences, so the gun does not know its end.
    let whole = put_together("End");
    assert_ne!(moved_by(&whole, "Fire"), Some((Name::new("End"), end(&whole))));
    // A part with sequences makes its objects known.
    let files = Made(vec![
        ("barrel.nif", with_moving(barrel(), "Reload", "Barrel")),
        ("muzzle.nif", with_moving(muzzle(), "Fire", "End")),
    ]);
    let whole = self::whole(with_moving(gun(), "Idle", "Body"), &[(0x801, 0), (0x802, 0)], Viewer::Anybody, &files);
    assert_eq!(moved_by(&whole, "Fire"), Some((Name::new("End"), end(&whole))));
    // The barrel itself has the name of its place now.
    assert_eq!(moved_by(&whole, "Reload"), Some((Name::new("P-Barrel"), whole.pieces[0].blocks.start)));
}

/// Broken files of mods can have such a thing.
#[test]
fn files_with_circles_do_not_stop_the_program() {
    let mut circle = barrel();
    let Block::NiNode(end) = &mut circle.blocks[1] else { unreachable!() };
    end.children.push(Child(Some(0)));
    let files = Made(vec![("barrel.nif", circle.clone())]);
    assert_eq!(x_of(&whole(gun(), &[(0x801, 0)], Viewer::Anybody, &files), "End"), Some(21.0));
    let (tree, root) = Tree::new(circle).unwrap();
    assert_eq!((tree.top(1), root), (0, 0));
    assert!(tree.children(1).is_empty());
}
