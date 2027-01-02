//! What files say about the triangles of meshes, and what our engine finds out from the corners alone.

use f4_formats::{
    archive::Archive,
    hkx::Object,
    nif::{Block, Nif},
};
use f4_oracle::data;
use f4_physics::{Shape, engine::contact::{Seams, pieces}};
use f4_scene::collision;

use crate::files::{self, Known, integer, object};

/// The numbers that the game has for the pieces of a mesh.
#[derive(Debug, Default)]
pub struct Numbers {
    triangles: Vec<u32>,
    solids: Vec<u32>,
}

impl Numbers {
    /// The number of a piece of ours, where the triangles come first.
    pub fn of(&self, piece: u32) -> u32 {
        let piece = piece as usize;
        self.triangles.get(piece).copied().unwrap_or_else(|| self.solids[piece - self.triangles.len()])
    }
}

/// A function that looks up a bit of a `hkBitField`.
fn bits(shape: Object, name: &str) -> impl Fn(usize) -> bool {
    let field = object(shape.get(name).unwrap());
    let words = object(field.get("storage").unwrap()).get("words").unwrap();
    let words: Vec<i64> = words.as_list().unwrap().iter().map(|word| word.as_integer().unwrap()).collect();
    move |bit| words.get(bit / 32).is_some_and(|word| word >> (bit % 32) & 1 != 0)
}

/// What a mesh says about its triangles, and the numbers of its pieces.
pub fn of_mesh(shape: Object) -> (Seams, Numbers) {
    let (is_flat, is_interior) = (bits(shape, "quadIsFlat"), bits(shape, "triangleIsInterior"));
    let data = shape.get("data").unwrap().as_object().unwrap();
    let tree = object(data.get("meshTree").unwrap());
    let pieces = tree.get("primitives").unwrap();
    let pieces: Vec<[i64; 4]> = pieces
        .as_list()
        .unwrap()
        .iter()
        .map(|piece| {
            let indices = object(piece).get("indices").unwrap();
            let indices = indices.as_list().unwrap();
            let indices: Vec<i64> = indices.iter().map(|index| index.as_integer().unwrap()).collect();
            <[i64; 4]>::try_from(indices).unwrap()
        })
        .collect();
    let (mut seams, mut numbers) = (Seams::default(), Numbers::default());
    for (section, own) in tree.get("sections").unwrap().as_list().unwrap().iter().enumerate() {
        let place = integer(object(object(own).get("primitives").unwrap()), "data") as usize;
        for (index, piece) in pieces[place >> 8..][..place & 0xff].iter().enumerate() {
            let number = section << 7 | index;
            let triangle = (number << 1) as u32;
            match *piece {
                [0xde, 0xad, 0xde, 0xad] => {}
                [_, b, c, d] if b == c && c == d => numbers.solids.push(triangle),
                [_, _, c, d] if c == d => {
                    seams.joined.push(false);
                    numbers.triangles.push(triangle);
                    seams.interior.push(is_interior(number << 1));
                }
                _ => {
                    seams.joined.extend([is_flat(number), false]);
                    numbers.triangles.extend([triangle, triangle | 1]);
                    seams.interior.extend([is_interior(number << 1), is_interior(number << 1 | 1)]);
                }
            }
        }
    }
    (seams, numbers)
}

#[test]
#[ignore = "needs the game's archives"]
fn flat_pairs_of_triangles_are_found_from_their_corners() {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is_mesh = |entry: &&f4_formats::archive::Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let (mut counts, mut inside) = ([0_usize; 4], 0);
    let mut digits = std::collections::BTreeMap::new();
    for entry in archive.entries().iter().filter(is_mesh).step_by(31) {
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let ours = collision::system(&system.data).unwrap();
            let file = Known::read(&system.data);
            for (&place, &wanted) in file.bits() {
                let own = pieces::digits(files::shape(&ours, place));
                *digits.entry((matches!(**files::shape(&ours, place), Shape::Mesh(_)), own as i32 - wanted as i32)).or_insert(0) += 1;
            }
            for (&place, known) in file.seams() {
                let Shape::Mesh(mesh) = &**files::shape(&ours, place) else { panic!("{:?}", data::path_of(entry)) };
                assert_eq!(known.joined.len(), mesh.triangles.len(), "{:?}", data::path_of(entry));
                for (wanted, own) in known.joined.iter().zip(&Seams::of(mesh).joined) {
                    counts[usize::from(*wanted) << 1 | usize::from(*own)] += 1;
                }
                inside += known.interior.iter().filter(|is_interior| **is_interior).count();
            }
        }
    }
    println!("{digits:?}");
    println!("neither, only ours, only the file, both: {counts:?}; {inside} triangles inside");
}
