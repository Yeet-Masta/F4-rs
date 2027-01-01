use std::collections::HashMap;

use glam::Vec3;

use super::{Header, Sections, expect};
use crate::{
    Error, Result,
    reader::Reader,
    visibility::{Bounds, Gate, Opening, PassageGate, PassageOpening, Side, StepBounds},
};

/// A portal that leads out of the map, in place of a tile.
pub(super) const NO_TILE: u32 = (1 << 26) - 1;

/// A portal of a tile, or a passage.
pub(super) struct RawPortal {
    /// The number of a tile or a room.
    pub(super) target: u32,
    pub(super) cell: u16,
    /// Whether the tile has less detail.
    pub(super) is_coarse: bool,
    /// Whether doors can close it.
    pub(super) is_gate: bool,
    /// Whether it leads out of the map.
    pub(super) is_exit: bool,
    pub(super) side: Side,
    plane: u16,
    places: [u32; 2],
}

impl RawPortal {
    pub(super) fn read(reader: &mut Reader) -> Result<Self> {
        let link: u32 = reader.read()?;
        let [plane, cell] = reader.read()?;
        let places = reader.read()?;
        let [is_coarse, is_gate, is_exit] = [26, 27, 28].map(|bit| link >> bit & 1 == 1);
        let side = Side { axis: (link >> 30) as usize, is_up: link >> 29 & 1 == 1 };
        if side.axis > 2 || (is_gate && plane != 0) {
            return Err(reader.invalid(format!("unknown kind of portal: {link:#x}")));
        }
        Ok(Self { target: link & NO_TILE, cell, is_coarse, is_gate, is_exit, side, plane, places })
    }

    fn rectangle(&self) -> StepBounds {
        let mut bounds = StepBounds { low: [self.plane; 3], high: [self.plane; 3] };
        for (next, sides) in (1..).zip(self.places) {
            let axis = (self.side.axis + next) % 3;
            bounds.low[axis] = (sides >> 16) as u16;
            bounds.high[axis] = sides as u16;
        }
        bounds
    }
}

/// Openings with doors, of which each has a part of two lists.
pub(super) struct Gates {
    corners_at: usize,
    corner_count: usize,
    /// Up to where the corners were read so far.
    corners_end: usize,
    doors_at: usize,
    door_count: usize,
    /// The gates of tiles.
    gates: Vec<Gate>,
    /// Which of [`gates`](Self::gates) a portal means. Those of several tiles can mean the same.
    numbers: HashMap<[u32; 2], usize>,
}

impl Gates {
    pub(super) fn new(header: &Header) -> Self {
        Self {
            corners_at: header.gate_corners_at,
            corner_count: header.gate_corner_count,
            corners_end: 0,
            doors_at: header.gate_doors_at,
            door_count: header.door_count,
            gates: Vec::new(),
            numbers: HashMap::new(),
        }
    }

    /// The doors of a gate and its corners, before which a passage has other things.
    fn read_gate(&mut self, file: &mut Sections, portal: &RawPortal) -> Result<(Vec<usize>, Vec<[f32; 3]>)> {
        let [(first_door, doors), (first_corner, corners)] =
            portal.places.map(|place| ((place >> 12) as usize, (place & 0xfff) as usize));
        let doors: Vec<u32> = file.list(self.doors_at + first_door * 4, doors)?;
        let doors: Vec<_> = doors.into_iter().map(|door| door as usize).collect();
        expect(doors.iter().all(|&door| door < self.door_count), self.doors_at, "there is no such door")?;
        self.corners_end = self.corners_end.max(first_corner + corners);
        Ok((doors, file.list(self.corners_at + first_corner * 12, corners)?))
    }

    pub(super) fn read_opening(&mut self, file: &mut Sections, portal: &RawPortal) -> Result<Opening> {
        if !portal.is_gate {
            return Ok(Opening::Rectangle(portal.rectangle()));
        }
        if let Some(&number) = self.numbers.get(&portal.places) {
            return Ok(Opening::Gate(number));
        }
        let (doors, corners) = self.read_gate(file, portal)?;
        let [low, high] = corners[..] else {
            return Err(Error::Invalid { position: self.corners_at, problem: "a gate is not a box".into() });
        };
        self.gates.push(Gate { doors, bounds: Bounds { low: low.into(), high: high.into() } });
        let number = self.gates.len() - 1;
        self.numbers.insert(portal.places, number);
        Ok(Opening::Gate(number))
    }

    pub(super) fn read_passage(&mut self, file: &mut Sections, portal: &RawPortal) -> Result<PassageOpening> {
        if !portal.is_gate {
            return Ok(PassageOpening::Rectangle(portal.rectangle()));
        }
        let (doors, corners) = self.read_gate(file, portal)?;
        let [center, normal, [offset, ref unknown_lengths @ ..], ref corners @ ..] = corners[..] else {
            return Err(Error::Invalid { position: self.corners_at, problem: "a gate has no plane".into() });
        };
        Ok(PassageOpening::Gate(Box::new(PassageGate {
            doors,
            center: center.into(),
            normal: normal.into(),
            offset,
            unknown_lengths: *unknown_lengths,
            corners: corners.iter().copied().map(Vec3::from).collect(),
        })))
    }

    /// The gates of tiles, if the corners end with the last gate.
    pub(super) fn finish(self) -> Result<Vec<Gate>> {
        expect(self.corners_end == self.corner_count, self.corners_at, "the corners of gates are not counted right")?;
        Ok(self.gates)
    }
}
