//! Large things, such as bridges and towers, that reach into more squares of land than their own.
//!
//! Somebody who is near one end of a bridge has to see all of it, also if the square with its middle is not loaded. So
//! each square names the large things that reach into it, and a large thing stays for as long as one of its squares is
//! there.
//!
//! The original only does so if the setting `bDisableLargeRefs` in `General` is off, and it is on by default.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, Forms, Link, furnishing::Static, world::World};
use glam::{Vec2, Vec3};

use crate::places::square_at;

settings! {
    /// What is large.
    pub struct Largeness {
        /// Whether large things are treated like all others.
        is_off: bool = Ini("bDisableLargeRefs:General", true),
        /// Larger things are large: from their middle to their edge, in game units.
        least_size: f32 = Game("fLargeRefMinSize", 1024.0),
    }
}

/// How large something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// The radius of its model and its scale.
    Model {
        /// From the middle of the model to its edge.
        radius: f32,
        /// How much larger it is.
        scale: f32,
    },
    /// Half of the size of the shape that it has instead of a model.
    Shape(Vec3),
}

impl Largeness {
    /// Whether something with a base of this type is large. Only buildings and the like are, and nothing that moves.
    pub fn is_large(&self, base: Tag, size: Size) -> bool {
        let size = match size {
            Size::Model { radius, scale } => radius * scale,
            Size::Shape(half_size) => half_size.length(),
        };
        base == Static::TAG && size > self.least_size
    }
}

/// A square of land in a world.
pub type Square = (Link<World>, [i16; 2]);

/// A large thing in a square that it reaches into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    /// The thing.
    pub reference: FormId,
    /// The square that it is in itself.
    pub home: [i16; 2],
}

/// Which large things reach into which squares, and which squares are there.
#[derive(Clone, Debug, Default)]
pub struct LargeReferences {
    overlaps: HashMap<Square, Vec<Overlap>>,
    /// The squares for which each thing is there.
    holders: HashMap<FormId, Vec<Square>>,
}

impl LargeReferences {
    /// What the plugins say.
    pub fn new(forms: &Forms) -> Self {
        let mut overlaps = HashMap::new();
        for world in &forms.worlds {
            for (&square, references) in &world.data.large_references {
                let known = references
                    .iter()
                    .filter_map(|large| Some(Overlap { reference: large.reference?.id, home: large.cell }));
                overlaps.insert((Link::new(world.id), square), known.collect());
            }
        }
        Self { overlaps, holders: HashMap::new() }
    }

    /// The large things that reach into a square.
    pub fn reaching(&self, square: Square) -> &[Overlap] {
        self.overlaps.get(&square).map_or(&[], Vec::as_slice)
    }

    /// Notes something large that came into a world at a place, in all squares with a record that it reaches into.
    pub fn add(&mut self, reference: FormId, world: Link<World>, place: Vec2, size: f32, forms: &Forms) {
        let home = square_at(place).map(|number| number as i16);
        let [first, last] = [-size, size].map(|size| square_at(place + size));
        let Some(cells) = forms.get(world).map(|world| &world.data.cells) else { return };
        let columns = (first[0]..=last[0]).flat_map(|x| (first[1]..=last[1]).map(move |y| [x as i16, y as i16]));
        for square in columns.filter(|square| cells.contains_key(square)) {
            self.overlaps.entry((world, square)).or_default().push(Overlap { reference, home });
        }
    }

    /// Forgets that something reaches anywhere in a world.
    pub fn remove(&mut self, reference: FormId, world: Link<World>) {
        for ((of, _), overlaps) in &mut self.overlaps {
            if *of == world {
                overlaps.retain(|overlap| overlap.reference != reference);
            }
        }
    }

    /// Notes that a square is there now. Gives the large things that have to be there because of it, and were not.
    ///
    /// Worlds that are all loaded at once have all of them anyway.
    pub fn hold(&mut self, square: Square, forms: &Forms) -> Vec<Overlap> {
        /// The flag of a world whose size is fixed.
        const HAS_FIXED_SIZE: u8 = 1 << 6;
        let world = forms.get(square.0);
        if world.is_none_or(|world| world.data.flags & HAS_FIXED_SIZE != 0) {
            return Vec::new();
        }
        let mut came = Vec::new();
        for &overlap in self.overlaps.get(&square).into_iter().flatten() {
            let holders = self.holders.entry(overlap.reference).or_default();
            if holders.is_empty() {
                came.push(overlap);
            }
            if !holders.contains(&square) {
                holders.push(square);
            }
        }
        came
    }

    /// Notes that a square is not there any more. Gives the large things that no other square needs.
    pub fn let_go(&mut self, square: Square) -> Vec<FormId> {
        let mut gone = Vec::new();
        for overlap in self.overlaps.get(&square).into_iter().flatten() {
            let Some(holders) = self.holders.get_mut(&overlap.reference) else { continue };
            holders.retain(|holder| *holder != square);
            if holders.is_empty() {
                self.holders.remove(&overlap.reference);
                gone.push(overlap.reference);
            }
        }
        gone
    }

    /// Whether something large is shown by itself: one of the squares that it is there for is near, and none of these
    /// has it in a mesh that was joined with others.
    pub fn is_shown(
        &self,
        reference: FormId,
        is_near: impl Fn(Square) -> bool,
        is_joined: impl Fn(Square) -> bool,
    ) -> bool {
        let mut near = self.holders.get(&reference).into_iter().flatten().filter(|square| is_near(**square)).peekable();
        near.peek().is_some() && !near.any(|square| is_joined(*square))
    }
}
