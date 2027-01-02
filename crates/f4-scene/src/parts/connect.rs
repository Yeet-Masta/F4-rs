//! How a part gets onto what it belongs to.
//!
//! A mesh names places for parts, such as `P-Barrel`, and the mesh of a part says where it belongs, such as `C-Barrel`.
//! The first two letters do not count. Behind a `|` there can be the number of a place, as in `P-ArmsTypeA1|2`, if there
//! are several of the same kind.

use std::collections::HashMap;

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{
    Block, Link,
    animation::{Controller, ControllerManager, NamedObject},
    object::{ConnectPoint, Text},
};

use super::{piston::Piston, tree::Tree};
use crate::mesh::extra::below;

/// Bit of [`Placed::flags`](f4_formats::nif::object::Placed::flags).
const HIDDEN: u32 = 1;

/// The name of a place for a part, taken apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlaceName<'a> {
    /// What belongs there.
    pub kind: &'a str,
    /// Which one of several it is. Empty if that does not matter.
    pub number: &'a str,
}

impl<'a> PlaceName<'a> {
    pub fn new(name: &'a str) -> Self {
        let rest = name.get(2..).unwrap_or_default();
        let (kind, number) = rest.split_once([',', '|']).unwrap_or((rest, ""));
        Self { kind, number }
    }

    /// Whether both can be the same place. The original tells capitals from small letters in `kind`, but only if nothing
    /// before had the same name in the other way, so they are the same here.
    fn fits(self, other: Self) -> bool {
        let is_any = self.number.is_empty() || other.number.is_empty();
        self.kind.eq_ignore_ascii_case(other.kind) && (is_any || self.number.eq_ignore_ascii_case(other.number))
    }
}

/// The name of an object for the place with a number: a `0` behind the last `|` stands for it.
pub(super) fn numbered(name: &str, number: Option<&str>) -> Option<String> {
    let number = number.filter(|number| !number.is_empty())?;
    let (start, end) = name.rsplit_once('|')?;
    end.starts_with('0').then(|| format!("{start}|{number}"))
}

/// Where the other object is for who stands at a place.
pub(super) fn place_of(point: &ConnectPoint) -> Transform {
    // A part keeps the size that the point names, also if that is 0.
    Transform { rotation: glam::Mat3::from_quat(point.rotation), translation: point.translation, scale: point.scale }
}

impl Tree {
    /// The place on an object that fits a name.
    pub fn point(&self, object: usize, name: PlaceName<'_>) -> Option<&ConnectPoint> {
        self.points(object)?.points.iter().find(|point| PlaceName::new(&point.name.0).fits(name))
    }

    /// The node that a place is on: one from `target` down, or from `other` down, or `target` itself.
    pub fn node_of(&self, parent: &Text, target: usize, number: Option<&str>, other: Option<usize>) -> usize {
        let name = Name::new(&numbered(&parent.0, number).unwrap_or_else(|| parent.0.to_string()));
        let found = self.find(target, name).or_else(|| self.find(other?, name));
        found.filter(|&found| self.node(found).is_some()).unwrap_or(target)
    }

    /// Hangs a part on an object or on something below it, and says whether it found a place there.
    ///
    /// A part that does not say where it belongs hangs on the object itself, and has found no place. `number` is that of
    /// its place, if there are several of the same kind.
    pub fn connect(&mut self, target: usize, part: usize, number: Option<&str>, pistons: &mut Vec<Piston>) -> bool {
        if self.belongs_to(part).is_none() {
            self.attach(target, part);
            return false;
        }
        // From top to bottom, as far as there are nodes.
        let nodes: Vec<usize> =
            below(&self.mesh, target).into_iter().filter(|&object| self.node(object).is_some()).collect();
        nodes.into_iter().any(|target| self.connect_here(target, part, number, pistons))
    }

    /// Hangs a part on an object that has a place for it.
    fn connect_here(&mut self, target: usize, part: usize, number: Option<&str>, pistons: &mut Vec<Piston>) -> bool {
        let Some(names) = self.belongs_to(part) else { return false };
        let moves_with_bones = names.skinned;
        let fitting = names.points.iter().find_map(|name| {
            let PlaceName { kind, number: own } = PlaceName::new(&name.0);
            self.point(target, PlaceName { kind, number: number.unwrap_or(own) })
        });
        let Some(point) = fitting.cloned() else { return false };

        let top = self.top(target);
        let node = self.node_of(&point.parent, target, number, Some(top));
        self.rename(part, Name::new(&point.name.0));
        self.attach(node, part);
        let place = place_of(&point);
        if moves_with_bones {
            for child in self.children(part) {
                self.put(child, place);
            }
            self.put(part, Transform::IDENTITY);
        } else {
            self.put(part, place);
        }
        self.number_all(part, number);
        if moves_with_bones {
            self.take_over_bones(part, top);
        }
        pistons.extend(self.piston(&point, target, part, number));
        self.take_over_sequences(part, top);
        true
    }

    fn put(&mut self, object: usize, place: Transform) {
        if let Some(placed) = self.placed_mut(object) {
            placed.transform = place;
        }
    }

    /// Gives a part and what hangs on it the names for the place with a number. The one with 0 keeps its names.
    fn number_all(&mut self, part: usize, number: Option<&str>) {
        if number == Some("0") {
            return;
        }
        for object in below(&self.mesh, part) {
            if let Some(name) = self.name(object).and_then(|name| numbered(&name, number)) {
                self.rename(object, Name::new(&name));
            }
        }
    }

    /// Lets the bones of the whole move a part, and not those that it brings. They are told by their names. What hangs on
    /// its own ones goes along, and bones that only the part has stay.
    fn take_over_bones(&mut self, part: usize, top: usize) {
        // The bones of the part that go, each with the one that takes its place, in the order in which they are found.
        let mut replaced: Vec<(usize, usize)> = Vec::new();
        for child in self.children(part) {
            let Some((skin, shape)) = self.skin_of(child) else { continue };
            let Block::BSSkinInstance(mut own) = self.mesh.blocks[skin].clone() else { continue };
            for bone in &mut own.bones {
                let Some((old, name)) = bone.0.and_then(|old| Some((old, self.name(old)?))) else { continue };
                match self.find(top, name) {
                    None => self.attach(top, old),
                    Some(same) if same == old => {
                        if let Some(placed) = self.placed_mut(old) {
                            placed.flags &= !HIDDEN;
                        }
                    }
                    Some(new) => {
                        bone.0 = Some(new);
                        if !replaced.contains(&(old, new)) {
                            replaced.push((old, new));
                        }
                    }
                }
            }
            own.skeleton = Link(Some(top));
            // Only the bones say where a skin is.
            self.put(child, Transform::IDENTITY);
            // Other shapes can share the skin.
            let own = self.add(Block::BSSkinInstance(own));
            if let Some(shape) = self.mesh.blocks[shape].shape_mut() {
                shape.geometry.skin = Link(Some(own));
            }
            self.attach(top, child);
        }
        self.remove_bones(&replaced);
        if self.children(part).is_empty() && self.points(part).is_none() {
            self.detach(part);
        }
    }

    /// The block with the bones of a shape, and the shape.
    fn skin_of(&self, object: usize) -> Option<(usize, usize)> {
        let skin = self.mesh.blocks.get(object)?.shape()?.geometry.skin;
        matches!(self.mesh.get(skin)?, Block::BSSkinInstance(_)).then_some((skin.0?, object))
    }

    /// Takes bones out for which there are others. Those get what hangs on them, unless it goes too.
    fn remove_bones(&mut self, replaced: &[(usize, usize)]) {
        let goes: HashMap<usize, usize> = replaced.iter().copied().collect();
        for &(old, new) in replaced {
            if self.node(new).is_some() {
                for child in self.children(old) {
                    if !goes.contains_key(&child) && !self.is_below(new, child) {
                        self.attach(new, child);
                    }
                }
            }
            self.detach(old);
        }
    }

    /// Gives the sequences of a part to the top, so that whoever plays one there plays that of the part. If two have the
    /// same name, the last one counts.
    ///
    /// They still belong to the manager of the part, which knows its objects. But what moves a node moves the one of the
    /// whole that is called like it, as far as the whole knows it already.
    fn take_over_sequences(&mut self, part: usize, top: usize) {
        let Some(from) = self.manager(part) else { return };
        let to = self.manager(top).unwrap_or_else(|| self.add_manager(top));
        let moved = match &self.mesh.blocks[from] {
            Block::NiControllerManager(manager) if from != to => manager.sequences.clone(),
            _ => return,
        };
        let Block::NiControllerManager(manager) = &mut self.mesh.blocks[to] else { return };
        manager.sequences.extend(&moved);
        let known = manager.names;
        for sequence in moved {
            self.find_nodes_of(sequence, known);
        }
        self.add_names(known, part);
    }

    /// Lets a sequence move the nodes that `known` names, in the place of its own ones.
    fn find_nodes_of(&mut self, sequence: Link, known: Link) {
        let Some(Block::NiControllerSequence(sequence)) = self.mesh.get(sequence) else { return };
        let Some(Block::NiControllerManager(manager)) = self.mesh.get(sequence.manager) else { return };
        let (Some(own), Some(Block::NiDefaultAVObjectPalette(known))) = (manager.names.0, self.mesh.get(known)) else {
            return;
        };
        let moving = sequence.items.iter().filter(|item| &*item.controller_kind == "NiTransformController");
        let found = moving.filter_map(|item| {
            let is_it = |named: &&NamedObject| named.name.0.eq_ignore_ascii_case(&item.object);
            Some(known.objects.iter().rfind(is_it)?.clone())
        });
        let found: Vec<NamedObject> = found.collect();
        if let Block::NiDefaultAVObjectPalette(own) = &mut self.mesh.blocks[own] {
            // The last one of a name counts.
            own.objects.extend(found);
        }
    }

    /// Lets sequences find the objects of a part.
    fn add_names(&mut self, names: Link, part: usize) {
        let named = below(&self.mesh, part).into_iter().filter_map(|object| {
            let name = self.name(object).filter(|name| !name.is_empty())?;
            Some(NamedObject { name: Text((*name).into()), object: Link(Some(object)) })
        });
        let named: Vec<_> = named.collect();
        if let Some(Block::NiDefaultAVObjectPalette(all)) = names.0.and_then(|names| self.mesh.blocks.get_mut(names)) {
            all.objects.extend(named);
        }
    }

    /// The block with the sequences of an object.
    fn manager(&self, object: usize) -> Option<usize> {
        let mut next = self.placed(object)?.object.controller;
        // A file with a circle of controllers must not stop the program.
        for _ in &self.mesh.blocks {
            match self.mesh.get(next)? {
                Block::NiControllerManager(_) => return next.0,
                block => next = block.controller()?.next,
            }
        }
        None
    }

    fn add_manager(&mut self, object: usize) -> usize {
        use f4_formats::nif::animation::ObjectNames;
        const RUNS_IN_A_CIRCLE: u16 = 0b1100;
        let names = ObjectNames { scene: Link(Some(object)), objects: Vec::new() };
        let names = self.add(Block::NiDefaultAVObjectPalette(Box::new(names)));
        self.add_names(Link(Some(names)), object);
        let next = self.placed(object).map_or(Link(None), |placed| placed.object.controller);
        let controller = Controller {
            next,
            flags: RUNS_IN_A_CIRCLE,
            frequency: 1.0,
            phase: 0.0,
            start: 0.0,
            end: 0.0,
            target: Link(Some(object)),
        };
        let manager =
            ControllerManager { controller, cumulative: false, sequences: Vec::new(), names: Link(Some(names)) };
        let manager = self.add(Block::NiControllerManager(Box::new(manager)));
        if let Some(placed) = self.placed_mut(object) {
            placed.object.controller = Link(Some(manager));
        }
        manager
    }

    /// Hangs an object where another one of the whole has a place for it, such as the muzzle flash at the end of the
    /// barrel. It keeps how it is turned. The lowest and first place counts, whatever its number is.
    pub fn move_to(&mut self, top: usize, object: Name, place: Name) {
        let Some(object) = self.find(top, object) else { return };
        let PlaceName { kind, .. } = PlaceName::new(&place);
        let found = bottom_up(self, top).into_iter().find_map(|owner| {
            let point = self.point(owner, PlaceName { kind, number: "" })?;
            Some((self.node_of(&point.parent, owner, None, None), point.translation))
        });
        let Some((node, translation)) = found else { return };
        if let Some(placed) = self.placed_mut(object) {
            placed.transform.translation = translation;
        }
        // Nothing hangs on itself.
        if !self.is_below(node, object) {
            self.attach(node, object);
        }
    }
}

/// An object and everything below it, each after what hangs on it.
fn bottom_up(tree: &Tree, from: usize) -> Vec<usize> {
    let mut all: Vec<usize> = tree.children(from).into_iter().flat_map(|child| bottom_up(tree, child)).collect();
    all.push(from);
    all
}
