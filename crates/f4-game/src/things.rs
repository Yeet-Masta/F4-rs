//! What is in a cell now, for everybody who draws it or bumps into it.

use std::sync::Arc;

use f4_formats::nif::Nif;
use f4_forms::{
    form::Form,
    placed::{PlacedObject, PlacedPerson},
};
use f4_gameplay::Engine;
use f4_scene::moving::{Change, Moving, Value, at_rest};
use f4_world::{
    Reference, ReferenceKey,
    cells::{Place, PlacedThing},
};
use glam::{Mat3, Vec3};

/// Something that is in a cell now.
pub struct Thing<'a> {
    /// Its key.
    pub key: ReferenceKey,
    /// How it is now.
    pub reference: &'a Reference,
    /// What its record says. What the game itself has made gets one here.
    pub record: Arc<PlacedThing>,
}

/// Everything that is there in a cell.
pub fn things_in(place: Place, engine: &Engine) -> impl Iterator<Item = Thing<'_>> {
    let Engine { cells, references, .. } = engine;
    cells.contents(place).iter().filter_map(|&key| {
        let reference = references.get(key).filter(|reference| !reference.is_disabled())?;
        let made_up = || made_up(reference, references.actor(key).is_some());
        Some(Thing { key, reference, record: cells.record(key).map_or_else(made_up, Arc::clone) })
    })
}

/// A record for what the running game has made, such as what somebody has built in a settlement.
fn made_up(reference: &Reference, is_actor: bool) -> Arc<PlacedThing> {
    let &Reference { base, flags, position, angle, .. } = reference;
    let id = reference.id();
    Arc::new(if is_actor {
        let mut data = PlacedPerson::default();
        (data.base, data.position, data.angle) = (base, position, angle);
        PlacedThing::Person(Box::new(Form { id, flags, data, ..Form::default() }))
    } else {
        let mut data = PlacedObject::default();
        (data.base, data.position, data.angle) = (base, position, angle);
        PlacedThing::Object(Box::new(Form { id, flags, data, ..Form::default() }))
    })
}

/// A mesh as it looks while the thing stands in the world and nobody uses it. What opens is closed, or else as far open
/// as it gets.
///
/// The place of the thing replaces that of the root of the mesh, which some files have.
pub fn standing(mut mesh: Nif, is_open: bool) -> Nif {
    const OPEN: &str = "Open";
    let mut moving = Moving::new(&mesh);
    if let Some(open) = moving.find(OPEN).filter(|_| is_open) {
        let end = moving.sequences()[open].duration();
        moving.play(OPEN, true, 0.0);
        // It begins with the first look.
        for change in [0.0, end].into_iter().flat_map(|now| moving.update(now)) {
            change.place(&mut mesh);
        }
    } else {
        mesh = at_rest(mesh);
    }
    for block in mesh.roots.clone().into_iter().filter_map(|root| root.0) {
        for value in [Value::Translation(Vec3::ZERO), Value::Rotation(Mat3::IDENTITY), Value::Scale(1.0)] {
            Change { block, value }.place(&mut mesh);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use f4_core::{maths::Transform, name::Name};
    use f4_formats::nif::{
        Block, Link,
        animation::{
            Controller, ControllerManager, Curve, Key, Keys, NamedObject, ObjectNames, RotationKeys, Sequence,
            SequenceItem, TransformInterpolator, TransformKeys,
        },
        object::{Node, Object, Placed, Text},
    };
    use glam::{Quat, Vec4};

    use super::*;

    const LEAF: usize = 1;
    const CAN_MOVE: u32 = 1 << 1;

    /// A door whose leaf moves 10 to the right in two seconds when it opens. In the file, it stands 5 to the right, and
    /// all of it somewhere else.
    fn door() -> Nif {
        let link = |block| Link(Some(block));
        let none = Name::new("");
        let node = |name, controller, children, transform| {
            let object = Object { name: Name::new(name), extra_data: Vec::new(), controller };
            let placed = Placed { object, flags: CAN_MOVE, transform, collision: Link(None) };
            Block::NiNode(Box::new(Node { placed, children }))
        };
        let controller = Controller {
            next: Link(None),
            flags: 8,
            frequency: 1.0,
            phase: 0.0,
            start: 0.0,
            end: 2.0,
            target: link(0),
        };
        let manager = ControllerManager { controller, cumulative: false, sequences: vec![link(4)], names: link(3) };
        let names = vec![NamedObject { name: Text("Leaf".into()), object: link(LEAF) }];
        let item = SequenceItem {
            interpolator: link(5),
            controller: Link(None),
            priority: u8::MAX,
            object: Name::new("Leaf"),
            property: none,
            controller_kind: Name::new("NiTransformController"),
            controller_id: none,
            interpolator_id: none,
        };
        let open = Sequence {
            name: Name::new("Open"),
            grow_by: 1,
            items: vec![item],
            weight: 1.0,
            text_keys: Link(None),
            cycle: 2,
            frequency: 1.0,
            start: 0.0,
            end: 2.0,
            manager: link(2),
            root: none,
            notes: Vec::new(),
        };
        // The lowest numbers stand for nothing.
        let way = TransformInterpolator {
            translation: Vec3::MIN,
            rotation: Quat::from_vec4(Vec4::MIN),
            scale: f32::MIN,
            keys: link(6),
        };
        let key = |(time, x)| Key { time, value: Vec3::X * x, tangents: None, tcb: None };
        let keys = TransformKeys {
            rotations: RotationKeys::Whole(Keys::default()),
            translations: Keys { curve: Curve::Linear, keys: [(0.0, 0.0), (2.0, 10.0)].map(key).to_vec() },
            scales: Keys::default(),
        };
        let rotation = Mat3::from_rotation_z(PI);
        let elsewhere = Transform { rotation, translation: Vec3::splat(300.0), scale: 2.0 };
        let blocks = vec![
            node("Door", link(2), vec![link(LEAF)], elsewhere),
            node("Leaf", Link(None), Vec::new(), Transform { translation: Vec3::X * 5.0, ..Transform::IDENTITY }),
            Block::NiControllerManager(Box::new(manager)),
            Block::NiDefaultAVObjectPalette(Box::new(ObjectNames { scene: link(0), objects: names })),
            Block::NiControllerSequence(Box::new(open)),
            Block::NiTransformInterpolator(Box::new(way)),
            Block::NiTransformData(Box::new(keys)),
        ];
        Nif { blocks, roots: vec![link(0)] }
    }

    #[test]
    fn doors_stand_closed_or_open() {
        let place = |door: &Nif, block: usize| door.blocks[block].placed().unwrap().transform;
        for (is_open, leaf) in [(false, 0.0), (true, 10.0)] {
            let door = standing(door(), is_open);
            assert_eq!(place(&door, LEAF).translation, Vec3::X * leaf);
            // The place of the door in the world comes instead.
            assert_eq!(place(&door, 0), Transform::IDENTITY);
        }
    }
}
