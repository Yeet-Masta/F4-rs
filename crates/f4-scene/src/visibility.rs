//! What a camera cannot see of a room because walls are before it, by what the editor found out.

use std::collections::{HashMap, HashSet};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    Result,
    nif::shape::{TriShape, VertexLayout, VertexPart},
    plugin::{self, GroupKind, Item, Items, Record},
    visibility::{Bounds, VisibilityMap},
};
use f4_forms::{
    cell::{Cell, Visibility},
    form::{Form, FormId, FormType},
    load_order::Plugin,
    placed::PlacedObject,
    record::Origin,
};
use f4_render::{
    View,
    visibility::{VisibilitySettings, Visible},
};
use glam::Vec3;
use half::f16;

use crate::cell;

/// The map of a room, for the things that are in it now.
///
/// It also has numbers for things, and for the pieces of combined meshes. Nothing here needs them: asking for the box of
/// each thing hides nearly as much, and does without the distances from which on the game does not show small things.
#[derive(Clone, Debug)]
pub struct RoomMap {
    map: VisibilityMap,
    /// For each of [`VisibilityMap::doors`], which thing it is, if it is there.
    doors: Vec<Option<FormId>>,
}

/// The file with the map of a room, or nothing if the game would not look for one, or if nobody knows when it was made.
///
/// It is in the folder of the first plugin that has the room, even if a later one made the map anew. The original does not
/// look at the date. It is 0 if the last plugin that changes the room does not say one.
///
/// # Errors
///
/// If a plugin is broken where it has the room.
pub fn file<'a>(
    plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>,
    cell: &Form<Cell>,
) -> Result<Option<String>> {
    /// Flag of the record: the room does without a map.
    const HAS_NO_MAP: u32 = 0x80;
    let &Visibility { date, cell: other, .. } = &cell.data.visibility;
    if cell.flags & HAS_NO_MAP != 0 || date == 0 {
        return Ok(None);
    }
    for (plugin, data) in plugins {
        if date_in(plugin, data, cell.id)?.is_some() {
            let number = other.map_or(cell.id, |other| other.id).0 & LOWER_DIGITS;
            return Ok(Some(format!(r"Vis\{}\{number:08X}.uvd", plugin.name)));
        }
    }
    Ok(None)
}

/// The part of a form's number that does not depend on the load order.
const LOWER_DIGITS: u32 = 0xff_ffff;

/// When a plugin says that the map of a room was made, which is 0 if it does not say, or nothing without the room.
fn date_in(plugin: &Plugin, data: &[u8], cell: FormId) -> Result<Option<u16>> {
    let record = find(plugin::read(data)?.1, plugin, cell)?;
    let form = record.map(|record| Form::<Cell>::read(&record, Origin { plugin, texts: None }, None));
    Ok(form.transpose()?.map(|(form, _)| form.data.visibility.date))
}

/// The record of a room in a plugin.
fn find<'a>(items: Items<'a>, plugin: &Plugin, cell: FormId) -> Result<Option<Record<'a>>> {
    for item in items {
        match item? {
            Item::Record(record) if record.tag == Cell::TAG && plugin.form_id(record.id) == cell => {
                return Ok(Some(record));
            }
            Item::Group(group) => {
                let has_rooms = match group.kind {
                    GroupKind::Type(tag) => tag == Cell::TAG,
                    GroupKind::InteriorBlock(_) | GroupKind::InteriorSubBlock(_) => true,
                    _ => false,
                };
                if has_rooms && let Some(found) = find(group.items, plugin, cell)? {
                    return Ok(Some(found));
                }
            }
            Item::Record(_) => {}
        }
    }
    Ok(None)
}

impl RoomMap {
    /// Takes the map of a room, or gives nothing if it does not fit the room any more.
    ///
    /// It was made by the first plugin that has its date. If a later one has a record of a thing that the map is about,
    /// what hid others may be gone. Things that are new are no problem, as they only hide more. The original uses the map
    /// anyway, and then does not draw what one should see. That a later plugin gave things another model is not noticed.
    ///
    /// # Errors
    ///
    /// If a plugin is broken where it has the room.
    pub fn new<'a>(
        map: VisibilityMap,
        plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>,
        cell: &Form<Cell>,
        things: &[Form<PlacedObject>],
    ) -> Result<Option<Self>> {
        let Cell { visibility, combined, .. } = &cell.data;
        let doors: HashSet<u32> = map.doors.iter().copied().collect();
        let is_known = |id: FormId| {
            let link = id.link();
            link.is_some_and(|link| visibility.references.contains(&link) || combined.references.contains_key(&link))
                || doors.contains(&(id.0 & LOWER_DIGITS))
        };
        let mut is_made = false;
        for (plugin, data) in plugins {
            if is_made {
                let changed: Vec<Form<PlacedObject>> = cell::things([(plugin, data)], cell.id)?;
                if changed.iter().any(|thing| is_known(thing.id)) {
                    return Ok(None);
                }
            } else {
                is_made = date_in(plugin, data, cell.id)? == Some(visibility.date);
            }
        }
        let things: HashMap<u32, FormId> = things.iter().map(|thing| (thing.id.0 & LOWER_DIGITS, thing.id)).collect();
        let doors = map.doors.iter().map(|door| things.get(door).copied()).collect();
        Ok(Some(Self { map, doors }))
    }

    /// Looks what a camera sees, or gives nothing if it is in a wall. Then everything has to be drawn.
    ///
    /// Of the doors that the map knows, `is_open` says through which one sees.
    pub fn seen_from(&self, view: &View, is_open: impl Fn(FormId) -> bool) -> Option<Visible> {
        /// The empty space of a map ends up to 64 units before a wall, and a map closes narrow gaps. With less leeway than
        /// this, pictures had holes, most of all from close to a wall. The game has at most 18, and its camera stays away
        /// from walls.
        const LEEWAY: f32 = 128.0;
        let settings = VisibilitySettings { leeway: LEEWAY, ..VisibilitySettings::default() };
        Visible::new(&self.map, view, &settings, |door| self.doors[door].is_none_or(&is_open))
    }
}

/// The box around the corners of triangles, or nothing if there are none.
pub fn bounds(shape: &TriShape) -> Option<Bounds> {
    bounds_of(shape.geometry.layout, &shape.vertices)
}

/// The box around corners that consist of this, or nothing if there are none.
pub fn bounds_of(layout: VertexLayout, corners: &[u8]) -> Option<Bounds> {
    let start = layout.offset(VertexPart::Position)?;
    let place = |corner: &[u8]| -> Option<Vec3> {
        let bytes = corner.get(start..)?;
        let number = |axis: usize| {
            Some(if layout.has_full_precision() {
                f32::from_le_bytes(*bytes.get(axis * 4..)?.first_chunk()?)
            } else {
                f16::from_le_bytes(*bytes.get(axis * 2..)?.first_chunk()?).to_f32()
            })
        };
        Some(Vec3::new(number(0)?, number(1)?, number(2)?))
    };
    let corners = corners.chunks_exact(layout.size().max(1)).filter_map(place);
    corners.map(|corner| Bounds { low: corner, high: corner }).reduce(around)
}

fn around(one: Bounds, other: Bounds) -> Bounds {
    Bounds { low: one.low.min(other.low), high: one.high.max(other.high) }
}

/// The box around a box that is at a place in the world.
pub fn in_world(bounds: &Bounds, place: &Transform) -> Bounds {
    let middle = place.point((bounds.low + bounds.high) * 0.5);
    let half = (bounds.high - bounds.low) * 0.5 * place.scale;
    let [x, y, z] = [place.rotation.x_axis, place.rotation.y_axis, place.rotation.z_axis].map(Vec3::abs);
    let half = x * half.x + y * half.y + z * half.z;
    Bounds { low: middle - half, high: middle + half }
}

/// The box around a sphere.
pub fn of_sphere(Sphere { center, radius }: Sphere) -> Bounds {
    Bounds { low: center - radius, high: center + radius }
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Frustum, name::Name};
    use f4_formats::{
        nif::{
            Link,
            object::{Object, Placed},
            shape::{Geometry, VertexLayout},
        },
        visibility::{
            Cell as Part, Gate, Opening, Place, Portal, RoomList, Side, StepBounds, Target, Tile, Tree, TreeNode,
        },
    };
    use glam::Mat3;

    use super::*;
    use crate::testing::{header, order, record};

    const ROOM: FormId = FormId(0x801);
    const DOOR: u32 = 0x820;

    fn group(label: u32, kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
        let contents = contents.concat();
        let head = [contents.len() as u32 + 24, label, kind, 0, 0].map(u32::to_le_bytes);
        [b"GRUP", head.as_flattened(), &contents].concat()
    }

    /// A plugin that has the room, with the date of its map if it says one, and with these things in it.
    fn plugin(date: Option<u16>, things: &[u32]) -> Vec<u8> {
        let date = date.map(u16::to_le_bytes);
        let fields: Vec<(&str, &[u8])> = date.iter().map(|date| ("VISI", &date[..])).collect();
        let things: Vec<_> = things.iter().map(|&id| record("REFR", id, 0, &[("DATA", &[0; 24])])).collect();
        let things = group(ROOM.0, 6, &[group(ROOM.0, 9, &things)]);
        let others = record("CELL", 0x800, 0, &[("VISI", &[9, 0])]);
        let block = group(0, 2, &[group(0, 3, &[others, record("CELL", ROOM.0, 0, &fields), things])]);
        [header(), group(u32::from_le_bytes(*b"CELL"), 0, &[block])].concat()
    }

    fn room(date: u16) -> Form<Cell> {
        let mut data = Cell::default();
        data.visibility.date = date;
        data.visibility.references.extend(FormId(0x810).link());
        data.combined.references.extend(FormId(0x811).link().map(|link| (link, 0)));
        Form { id: ROOM, data, ..Form::default() }
    }

    /// Two halves of a box that is 2000 wide and 1000 long and high, with a door between them that is as large as they are.
    fn map() -> VisibilityMap {
        const END: u16 = StepBounds::STEPS;
        let size = Vec3::new(2000.0, 1000.0, 1000.0);
        let bounds = Bounds { low: Vec3::ZERO, high: size };
        let half = |number: usize, from, to| Part {
            portals: number..number + 1,
            objects: 0..0,
            rooms: RoomList::One(0),
            bounds: StepBounds { low: [from, 0, 0], high: [to, END, END] },
        };
        let way = |cell, is_up| Portal {
            target: Some(Target { tile: 0, cell }),
            side: Side { axis: 0, is_up },
            opening: Opening::Gate(0),
        };
        let halves = vec![TreeNode::Split { axis: 0, at: None, children: 1 }, TreeNode::Leaf(0), TreeNode::Leaf(1)];
        let tile = Tile {
            bounds,
            tree: Tree { nodes: halves },
            places: vec![Place::Cell(0), Place::Cell(1)],
            cuts: Vec::new(),
            margin: 0.0,
            detail: 1.0,
            cells: vec![half(0, 0, END / 2), half(1, END / 2, END)],
            portals: vec![way(1, true), way(0, false)],
            coarse_cells: Vec::new(),
            borders: Vec::new(),
        };
        let opening = Bounds { low: Vec3::new(999.0, 0.0, 0.0), high: Vec3::new(1001.0, 1000.0, 1000.0) };
        VisibilityMap {
            made_with: "test".into(),
            bounds,
            tree: Tree { nodes: vec![TreeNode::Leaf(0)] },
            tiles: vec![Some(tile)],
            least_detail_distance: 0.0,
            objects: Vec::new(),
            object_runs: Vec::new(),
            doors: vec![DOOR],
            gates: vec![Gate { doors: vec![0], bounds: opening }],
            rooms: Vec::new(),
            passages: Vec::new(),
            room_runs: Vec::new(),
        }
    }

    #[test]
    fn maps_are_where_the_first_plugin_has_them() {
        let order = order();
        let path = |room: &Form<Cell>, files: [&[u8]; 2]| file(order.plugins().iter().zip(files), room).unwrap();
        let (dated, undated) = (plugin(Some(5), &[]), plugin(None, &[]));
        let empty = header();
        assert_eq!(path(&room(5), [&dated, &dated]).as_deref(), Some(r"Vis\first.esm\00000801.uvd"));
        // Even if only the second one has made a map.
        assert_eq!(path(&room(5), [&undated, &dated]).as_deref(), Some(r"Vis\first.esm\00000801.uvd"));
        assert_eq!(path(&room(5), [&empty, &dated]).as_deref(), Some(r"Vis\second.esm\00000801.uvd"));
        assert_eq!(path(&room(5), [&empty, &empty]), None);

        assert_eq!(path(&room(0), [&dated, &undated]), None, "a later plugin does not say when the map was made");
        assert_eq!(path(&Form { flags: 0x80, ..room(5) }, [&dated, &dated]), None, "the room does without");
        let mut other = room(5);
        other.data.visibility.cell = Some(f4_forms::form::Link::new(FormId(0x0123_4567)));
        assert_eq!(path(&other, [&dated, &dated]).as_deref(), Some(r"Vis\first.esm\00234567.uvd"));
    }

    #[test]
    fn maps_do_not_fit_rooms_that_were_changed_later() {
        let [known, combined, other, new] = [0x810, 0x811, 0x812, 0x100_0810];
        let order = order();
        let fits = |first: &[u8], second: &[u8]| {
            let plugins = order.plugins().iter().zip([first, second]);
            RoomMap::new(map(), plugins, &room(5), &[]).unwrap().is_some()
        };
        let made = plugin(Some(5), &[known, combined, other, DOOR]);
        assert!(fits(&made, &header()));
        let changes: [(&[u32], bool); 5] =
            [(&[], true), (&[other, new], true), (&[known], false), (&[other, combined], false), (&[DOOR], false)];
        for (things, expected) in changes {
            assert_eq!(fits(&made, &plugin(Some(5), things)), expected, "{things:x?}");
        }
        // What the second one changes does not matter if it made the map.
        assert!(fits(&plugin(Some(4), &[known]), &plugin(Some(5), &[known, DOOR])));
    }

    #[test]
    fn closed_doors_hide_what_is_behind_them() {
        let thing = |id| Form::<PlacedObject> { id: FormId(id), ..Form::default() };
        let order = order();
        let file = plugin(Some(5), &[]);
        let look = |things: &[Form<PlacedObject>], is_open: bool| {
            let map = RoomMap::new(map(), order.plugins().iter().zip([&file[..]]), &room(5), things).unwrap().unwrap();
            let rotation = Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y);
            let camera = Transform { rotation, translation: Vec3::new(500.0, 500.0, 500.0), scale: 1.0 };
            let (near, far) = (5.0, 10_000.0);
            let frustum = Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near, far, orthographic: false };
            let is_open = |door| {
                assert_eq!(door, FormId(DOOR));
                is_open
            };
            let sight = map.seen_from(&View::new(&camera, &frustum), is_open).unwrap();
            // Flat things at so many units to the east, of which the door is at 1000. With its leeway, the room ends 128
            // behind it, and each thing begins 128 before its place.
            [900.0, 1250.0, 1265.0, 1900.0].map(|x| {
                sight.sees(&Bounds { low: Vec3::new(x, 480.0, 480.0), high: Vec3::new(x + 1.0, 520.0, 520.0) })
            })
        };
        let things = [thing(0x810), thing(DOOR)];
        assert_eq!(look(&things, false), [true, true, false, false]);
        assert_eq!(look(&things, true), [true; 4]);
        // One sees through a door that is gone.
        assert_eq!(look(&things[..1], false), [true; 4]);
    }

    #[test]
    fn boxes_are_around_all_corners() {
        let shape = |bits, vertices: Vec<u8>| {
            let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
            let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
            let [skin, shader, alpha] = [Link(None); 3];
            let layout = VertexLayout { bits };
            let geometry = Geometry { placed, bound: Sphere::default(), skin, shader, alpha, layout };
            TriShape { geometry, vertex_count: 2, vertices, triangles: Vec::new() }
        };
        // Four numbers for the place of each corner, and nothing else. 0x4000 is 2 as a small float, and 0xC400 is -4.
        const HAS_PLACE: u64 = 1 << 44;
        const IS_PRECISE: u64 = 1 << 54;
        let small = [0x4000_u16, 0, 0xc400, 0x7bff, 0, 0x3c00, 0x4000, 0x7bff].map(u16::to_le_bytes);
        let expected = Some(Bounds { low: Vec3::new(0.0, 0.0, -4.0), high: Vec3::new(2.0, 1.0, 2.0) });
        assert_eq!(bounds(&shape(HAS_PLACE | 2, small.as_flattened().to_vec())), expected);
        let precise = [2.0_f32, 0.0, -4.0, 9e9, 0.0, 1.0, 2.0, 9e9].map(f32::to_le_bytes);
        assert_eq!(bounds(&shape(HAS_PLACE | IS_PRECISE | 4, precise.as_flattened().to_vec())), expected);
        assert_eq!(bounds(&shape(HAS_PLACE | 2, Vec::new())), None);
        assert_eq!(bounds(&shape(0, vec![0; 16])), None);
    }

    #[test]
    fn boxes_turn_with_things() {
        let bounds = Bounds { low: Vec3::new(0.0, -1.0, 2.0), high: Vec3::new(4.0, 1.0, 3.0) };
        // A quarter of a turn to the left: what was in the east is in the north.
        let rotation = Mat3::from_cols(Vec3::Y, Vec3::NEG_X, Vec3::Z);
        let place = Transform { rotation, translation: Vec3::new(10.0, 20.0, 30.0), scale: 2.0 };
        let expected = Bounds { low: Vec3::new(8.0, 20.0, 34.0), high: Vec3::new(12.0, 28.0, 36.0) };
        assert_eq!(in_world(&bounds, &place), expected);
    }
}
