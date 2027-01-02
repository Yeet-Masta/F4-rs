//! Things that consist of parts, put together: weapons, armor, robots, and frames of power armor.
//!
//! An [`Assembly`] says which parts something has, and each part is a mesh of its own. [`put_together`] hangs them on
//! each other and gives one mesh for the whole, in which each part is what the original makes of it. All that works with
//! a mesh works with it too: what one sees of it, its bodies, its animations, and how large it is.
//!
//! The original does this with the same function for things in the world, for what somebody holds or wears, and for
//! menus. What differs is [who looks](Viewer) and [whose materials count](Order).

mod bodies;
mod connect;
mod paint;
mod piston;
mod spots;
mod tree;

use std::{collections::BTreeMap, ops::Range};

use f4_core::name::Name;
use f4_formats::nif::Nif;
use f4_forms::{
    Forms, Link,
    instance::{Additions, Assembly},
    keyword::call::ModelCall,
    part::Part,
};

pub use self::{
    bodies::{Joined, joined_bodies},
    paint::Paint,
    piston::{Piston, Stroke},
    spots::{casing_exit, grip, muzzle, node_at},
};
use self::{paint::Painter, tree::Tree};

/// The files that parts need.
pub trait Files {
    /// A mesh, by its path in the folder `Meshes`.
    fn mesh(&self, path: &str) -> Option<Nif>;

    /// Whether there is such a mesh.
    fn has_mesh(&self, path: &str) -> bool;

    /// Whether there is a material, by its path in the folder `Materials`.
    fn has_material(&self, path: &str) -> bool;
}

/// Who looks at a thing. Parts can have finer meshes for who is near.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Viewer {
    /// Somebody else: things in the world and in hands of others.
    #[default]
    Anybody,
    /// The player, who sees the thing on the own body from outside.
    Player,
    /// The player, through the own eyes. Weapons in menus look like this too.
    PlayersEyes,
}

/// Whose materials count if several change the same one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// Those of the whole thing come last. So it is in the world, in menus and for weapons in hands.
    #[default]
    ThingLast,
    /// Those that each part has for itself come last. So it is for clothes and armor that somebody wears.
    PartsLast,
}

/// A thing that consists of parts.
#[derive(Clone, Copy, Debug)]
pub struct Thing<'a> {
    /// Its parts.
    pub assembly: &'a Assembly,
    /// What its form changes about its own mesh. A thing in the world can have another swap of its own instead.
    pub paint: Paint,
    /// What its parts add to it, from [`MadeWeapon`](f4_forms::instance::MadeWeapon) and its like.
    pub additions: Option<&'a Additions<'a>>,
    /// Who looks at it.
    pub viewer: Viewer,
    /// Whose materials count.
    pub order: Order,
}

/// A thing with all its parts.
#[derive(Clone, Debug)]
pub struct Whole {
    /// Everything as one mesh with one root. The materials in it are those that the thing has.
    pub mesh: Nif,
    /// The places in textures with the colors of palettes, by the block of the shape. The others have that of their
    /// material.
    pub colors: BTreeMap<usize, f32>,
    /// The parts that were loaded, in their order.
    pub pieces: Vec<Piece>,
    /// Shafts that have to be moved whenever something they are on has moved.
    pub pistons: Vec<Piston>,
}

/// A part of a [`Whole`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Which part it is.
    pub part: Link<Part>,
    /// Which one of several places it is at.
    pub index: u8,
    /// The blocks that came with its mesh.
    pub blocks: Range<usize>,
    /// Whether it has found its place. One does not see the others, unless they do not say where they belong.
    pub is_attached: bool,
}

/// Puts a thing together. Nothing if there is nothing to see in `base`, its own mesh.
///
/// Parts can come in any order: one can be put on another that has no place itself yet.
pub fn put_together(base: Nif, thing: &Thing<'_>, forms: &Forms, files: &impl Files) -> Option<Whole> {
    let (mut tree, root) = Tree::new(base)?;
    let mut painter = Painter::new(forms, files);
    if thing.order == Order::PartsLast {
        painter.paint_over(&tree.mesh, root, thing.paint, thing.additions);
    }
    let mut loaded = load(&mut tree, thing, forms, files);
    // Materials that the parts change once more lose the color that the form has given them.
    painter.paint_over(&tree.mesh, root, Paint::default(), thing.additions);
    for part in loaded.iter().flatten() {
        painter.paint_over(&tree.mesh, part.root, Paint::default(), thing.additions);
    }
    let mut pistons = Vec::new();
    for current in 0..loaded.len() {
        let Some(LoadedPart { root: part, paint, index, .. }) = loaded[current] else { continue };
        painter.paint(&tree.mesh, part, paint);
        let number = (index != 0).then(|| index.to_string());
        // First on the thing itself, then on the other parts from the last one but one back, and then from the first.
        let others = (0..loaded.len().saturating_sub(1)).rev().chain(0..loaded.len());
        let others = others.filter_map(|other| Some(loaded[other].as_ref()?.root));
        let targets: Vec<usize> = [root].into_iter().chain(others).collect();
        // Nothing hangs on itself.
        let has_place = targets
            .into_iter()
            .any(|target| !tree.is_below(target, part) && tree.connect(target, part, number.as_deref(), &mut pistons));
        if let Some(part) = &mut loaded[current] {
            part.piece.is_attached = has_place;
        }
    }
    for (node, place) in moved_nodes(thing, forms) {
        tree.move_to(root, node, place);
    }
    if thing.order == Order::ThingLast {
        painter.paint_over(&tree.mesh, root, thing.paint, thing.additions);
    }
    let colors = painter.finish(&mut tree.mesh);
    let pieces = loaded.into_iter().flatten().map(|part| part.piece).collect();
    pistons.retain(|piston| tree.is_below(piston.nodes[0], root));
    Some(Whole { mesh: tree.mesh, colors, pieces, pistons })
}

/// A part whose mesh is there.
struct LoadedPart {
    root: usize,
    paint: Paint,
    index: u8,
    piece: Piece,
}

/// Takes in the meshes of all parts that have one, or nothing in the place of those that cannot be read. Parts that are
/// turned off change no numbers, but one sees them.
fn load(tree: &mut Tree, thing: &Thing<'_>, forms: &Forms, files: &impl Files) -> Vec<Option<LoadedPart>> {
    let loaded = thing.assembly.parts.iter().filter_map(|attached| {
        let model = &forms.get(attached.part)?.data.model;
        let path = model.model.path.as_deref().filter(|path| !path.is_empty())?;
        let start = tree.mesh.blocks.len();
        let root = files.mesh(&seen_by(path, thing.viewer, files)).and_then(|mesh| tree.take_in(mesh));
        Some(root.map(|root| LoadedPart {
            root,
            paint: model.into(),
            index: attached.index,
            piece: Piece {
                part: attached.part,
                index: attached.index,
                blocks: start..tree.mesh.blocks.len(),
                is_attached: false,
            },
        }))
    });
    loaded.collect()
}

/// The mesh of a part for who looks at it.
fn seen_by(path: &str, viewer: Viewer, files: &impl Files) -> String {
    let endings: &[&str] = match viewer {
        Viewer::Anybody => &[],
        Viewer::Player => &["_1"],
        Viewer::PlayersEyes => &["_1st", "_1"],
    };
    let (start, extension) = path.rfind('.').map_or((path, ""), |dot| path.split_at(dot));
    let finer = endings.iter().map(|ending| format!("{start}{ending}{extension}"));
    { finer }.find(|path| files.has_mesh(path)).unwrap_or_else(|| path.to_owned())
}

/// The nodes that labels of the thing send somewhere else, each with the name of the place.
fn moved_nodes(thing: &Thing<'_>, forms: &Forms) -> Vec<(Name, Name)> {
    let labels = thing.additions.into_iter().flat_map(|additions| additions.keywords.as_slice());
    let calls = labels.filter_map(|&label| ModelCall::of(forms.get(label)?));
    calls.map(|ModelCall::MoveNode { node, to }| (node, to)).collect()
}

#[cfg(test)]
mod tests;
