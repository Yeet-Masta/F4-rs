//! What a camera cannot see of a room because walls are before it, by what the editor found out.

use std::collections::{HashMap, HashSet};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    Result,
    nif::shape::{TriShape, VertexPart},
    plugin::{self, GroupKind, Item, Items, Record},
    visibility::{Bounds, ObjectId, VisibilityMap},
};
use f4_forms::{
    Forms,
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
#[derive(Clone, Debug)]
pub struct RoomMap {
    map: VisibilityMap,
    /// For each of [`VisibilityMap::doors`], whether one sees through it.
    is_open: Vec<bool>,
    /// Where things are in [`VisibilityMap::objects`].
    numbers: HashMap<FormId, usize>,
}

/// What a camera sees of a room.
#[derive(Clone, Debug)]
pub struct Sight<'a> {
    room: &'a RoomMap,
    visible: Visible,
}

/// The file with the map of a cell, or nothing if the game would not look for one, or if nobody knows when it was made.
///
/// It is in the folder of the first plugin that has the cell, even if a later one made it anew. The original does not look
/// at the date. A plugin that changes the cell with an editor that knows nothing of maps leaves it out.
pub fn file<'a>(
    plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>,
    cell: &Form<Cell>,
) -> Result<Option<String>> {
    /// Flag of the record: the cell does without a map.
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

/// When a plugin says that the map of a cell was made, or nothing if it does not have the cell.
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
    /// If a plugin is broken where it has the cell.
    pub fn new<'a>(
        map: VisibilityMap,
        plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>,
        cell: &Form<Cell>,
        things: &[Form<PlacedObject>],
        forms: &Forms,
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
                if cell::things([(plugin, data)], cell.id)?.iter().any(|thing| is_known(thing.id)) {
                    return Ok(None);
                }
            } else {
                is_made = date_in(plugin, data, cell.id)? == Some(visibility.date);
            }
        }
        let others = things.iter().map(|thing| (thing.id, thing)).collect();
        let closed: HashSet<u32> = things
            .iter()
            .filter(|thing| cell::is_there(thing, &others) && is_closed_door(&thing.data, forms))
            .map(|thing| thing.id.0 & LOWER_DIGITS)
            .collect();
        let is_open = map.doors.iter().map(|door| !closed.contains(door)).collect();
        let numbers = numbers(&map, visibility);
        Ok(Some(Self { map, is_open, numbers }))
    }

    /// Looks what a camera sees, or gives nothing if it is in a wall. Then everything has to be drawn.
    pub fn seen_from(&self, view: &View) -> Option<Sight<'_>> {
        let visible = Visible::new(&self.map, view, &VisibilitySettings::default(), |door| self.is_open[door])?;
        Some(Sight { room: self, visible })
    }
}

/// Finds the objects of a map that are things of their own, and not part of a combined mesh.
///
/// The map knows the plugin of a thing only if it is the first one. The cell has the whole numbers.
fn numbers(map: &VisibilityMap, visibility: &Visibility) -> HashMap<FormId, usize> {
    let objects: HashMap<ObjectId, usize> =
        map.objects.iter().zip(0..).map(|(object, number)| (object.id, number)).collect();
    let things = visibility.references.iter();
    things.filter_map(|link| Some((link.id, *objects.get(&ObjectId::new(link.id.0))?))).collect()
}

fn is_closed_door(thing: &PlacedObject, forms: &Forms) -> bool {
    thing.actions & PlacedObject::IS_OPEN == 0 && thing.base.is_some_and(|base| forms.doors.get(base.id).is_some())
}

impl Sight<'_> {
    /// Whether one may see any of a thing, or of a part of it, that is in a box.
    pub fn sees(&self, thing: FormId, bounds: &Bounds) -> bool {
        let is_hidden = self.room.numbers.get(&thing).is_some_and(|&number| {
            // From far away the map hides small things, which the game lets fade before.
            let has_limits =
                self.room.map.objects[number].distances.is_some_and(|limits| limits.far_squared < f32::MAX);
            !has_limits && !self.visible.objects[number]
        });
        !is_hidden && self.sees_box(bounds)
    }

    /// Whether one may see anything in a box.
    pub fn sees_box(&self, bounds: &Bounds) -> bool {
        self.visible.sees(bounds)
    }
}

/// The box around the corners of triangles, or nothing if there are none.
pub fn bounds(shape: &TriShape) -> Option<Bounds> {
    let layout = shape.geometry.layout;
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
    let corners = shape.vertices.chunks_exact(layout.size().max(1)).filter_map(place);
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
pub fn around_sphere(Sphere { center, radius }: Sphere) -> Bounds {
    Bounds { low: center - radius, high: center + radius }
}
