//! What is in a cell.

use std::collections::HashMap;

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_formats::{
    Result,
    plugin::{self, GroupKind, Item, Items, Record},
};
use f4_forms::{
    form::{Form, FormId, FormType},
    land::Land,
    load_order::Plugin,
    placed::{Placed, PlacedObject},
    record::Origin,
};
use glam::Vec3;

/// Reads the things in a cell from plugins with their contents, in their order, or the people in it. A later plugin
/// replaces what it changes.
///
/// The original also takes a thing away that a later plugin puts into another cell. This does not look there.
///
/// # Errors
///
/// If a plugin is broken where it has the cell.
pub fn things<'a, const TAG: u32>(
    plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>,
    cell: FormId,
) -> Result<Vec<Form<Placed<TAG>>>> {
    let mut things = Things { found: Vec::new(), places: HashMap::new() };
    for (plugin, data) in plugins {
        each_record(plugin::read(data)?.1, plugin, cell, &mut |record| {
            if record.tag == Placed::<TAG>::TAG { things.add(record, plugin) } else { Ok(()) }
        })?;
    }
    Ok(things.found)
}

/// Reads the land of a cell outside from plugins with their contents, in their order.
///
/// # Errors
///
/// If a plugin is broken where it has the cell.
pub fn land<'a>(plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>, cell: FormId) -> Result<Option<Form<Land>>> {
    let mut land = None;
    for (plugin, data) in plugins {
        each_record(plugin::read(data)?.1, plugin, cell, &mut |record| {
            if record.tag == Land::TAG {
                land = Some(Form::read(record, Origin { plugin, texts: None }, land.as_ref())?.0);
            }
            Ok(())
        })?;
    }
    Ok(land)
}

/// Gives all records of a cell in a plugin to `use_record`.
fn each_record(
    items: Items<'_>,
    plugin: &Plugin,
    cell: FormId,
    use_record: &mut impl FnMut(&Record<'_>) -> Result<()>,
) -> Result<()> {
    for item in items {
        match item? {
            Item::Group(group) => {
                let may_have_it = match group.kind {
                    GroupKind::Type(tag) => matches!(&tag.0, b"CELL" | b"WRLD"),
                    GroupKind::Topic(_) | GroupKind::Quest(_) => false,
                    GroupKind::Cell(id) | GroupKind::CellPersistent(id) | GroupKind::CellTemporary(id) => {
                        plugin.form_id(id) == cell
                    }
                    _ => true,
                };
                if may_have_it {
                    each_record(group.items, plugin, cell, use_record)?;
                }
            }
            Item::Record(record) if record.flags & Record::IGNORED == 0 => use_record(&record)?,
            Item::Record(_) => {}
        }
    }
    Ok(())
}

struct Things<const TAG: u32> {
    found: Vec<Form<Placed<TAG>>>,
    /// Where which thing is in `found`.
    places: HashMap<FormId, usize>,
}

impl<const TAG: u32> Things<TAG> {
    fn add(&mut self, record: &Record<'_>, plugin: &Plugin) -> Result<()> {
        let place = self.places.get(&plugin.form_id(record.id)).copied();
        let origin = Origin { plugin, texts: None };
        let (thing, _) = Form::read(record, origin, place.map(|place| &self.found[place]))?;
        if let Some(place) = place {
            self.found[place] = thing;
        } else {
            self.places.insert(thing.id, self.found.len());
            self.found.push(thing);
        }
        Ok(())
    }
}

/// Whether a thing or somebody is there when a game starts.
///
/// Some are only there with or without another one. If that one is in another cell, this takes it for being there.
pub fn is_there<const TAG: u32>(thing: &Form<Placed<TAG>>, others: &HashMap<FormId, &Form<PlacedObject>>) -> bool {
    /// Flag of the record.
    const STARTS_AWAY: u32 = 0x800;
    const ONLY_WITHOUT: u8 = 1;
    /// Nothing depends on so many others.
    const MOST: usize = 16;
    let mut is_opposite = false;
    let (mut flags, mut parent) = (thing.flags, thing.data.enable_parent);
    for _ in 0..MOST {
        if flags & Form::<PlacedObject>::DELETED != 0 {
            return false;
        }
        let Some(link) = parent else { return (flags & STARTS_AWAY == 0) != is_opposite };
        is_opposite ^= link.flags & ONLY_WITHOUT != 0;
        let Some(next) = others.get(&link.object.id) else { return !is_opposite };
        (flags, parent) = (next.flags, next.data.enable_parent);
    }
    false
}

/// Where a thing is, or where somebody stands.
pub fn place<const TAG: u32>(thing: &Placed<TAG>) -> Transform {
    /// The game has sizes in hundredths.
    const PART: f32 = 0.01;
    Transform {
        rotation: rotation::from_angles(AngleOrder::Xyz, thing.angle),
        translation: thing.position,
        scale: f32::from(thing.scale) * PART,
    }
}

/// Where someone stands who comes into a cell without a door, and where they look.
///
/// The original also looks for the other side of doors if there is no marker. This takes any thing then.
pub fn start(things: &[Form<PlacedObject>]) -> Option<(Vec3, Vec3)> {
    /// For exactly this, a place with a direction, and a place.
    const MARKERS: [FormId; 3] = [FormId(0x32), FormId(0x34), FormId(0x3B)];
    /// The last one of these has no direction.
    const DIRECTED: usize = 2;
    let last =
        |marker| things.iter().rfind(|thing| !thing.is_deleted() && thing.data.base.map(|base| base.id) == marker);
    for (number, marker) in MARKERS.into_iter().enumerate() {
        if let Some(thing) = last(Some(marker)) {
            let angle = if number < DIRECTED { thing.data.angle } else { Vec3::ZERO };
            return Some((thing.data.position, angle));
        }
    }
    things.iter().rfind(|thing| !thing.is_deleted()).map(|thing| (thing.data.position, Vec3::ZERO))
}

#[cfg(test)]
mod tests {
    use f4_forms::{form::Link, placed::EnableParent};

    use super::*;
    use crate::testing::{header, order, record};

    fn group(label: u32, kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
        let contents = contents.concat();
        let head = [contents.len() as u32 + 24, label, kind, 0, 0].map(u32::to_le_bytes);
        [b"GRUP", head.as_flattened(), &contents].concat()
    }

    /// A thing that is this far in the east.
    fn thing(id: u32, flags: u32, x: f32) -> Vec<u8> {
        let place: Vec<u8> = [x, 0.0, 0.0, 0.0, 0.0, 0.0].iter().flat_map(|number| number.to_le_bytes()).collect();
        record("REFR", id, flags, &[("DATA", &place)])
    }

    /// A plugin with groups for everything in two cells.
    fn plugin(first: &[Vec<u8>], second: &[Vec<u8>]) -> Vec<u8> {
        const TEMPORARY: u32 = 9;
        const CELL: u32 = 6;
        let cell = |id, things| group(id, CELL, &[group(id, TEMPORARY, things)]);
        let cells = [cell(0x800, first), cell(0x801, second)];
        let cells = group(0, 2, &[group(0, 3, &cells)]);
        [header(), group(u32::from_le_bytes(*b"CELL"), 0, &[cells])].concat()
    }

    #[test]
    fn later_plugins_change_what_is_in_a_cell() {
        let order = order();
        let first = plugin(
            &[thing(0x810, 0, 1.0), thing(0x811, 0, 2.0), thing(0x812, Record::IGNORED, 3.0)],
            &[thing(0x813, 0, 4.0)],
        );
        let second = plugin(&[thing(0x810, Record::DELETED, 5.0), thing(0x100_0810, 0, 6.0)], &[]);
        let plugins = order.plugins().iter().zip([&first[..], &second[..]]);
        let things: Vec<Form<PlacedObject>> = things(plugins, FormId(0x800)).unwrap();
        let things: Vec<_> =
            things.iter().map(|thing| (thing.id.0, thing.is_deleted(), thing.data.position.x)).collect();
        assert_eq!(things, [(0x810, true, 5.0), (0x811, false, 2.0), (0x100_0810, false, 6.0)]);
    }

    #[test]
    fn things_can_depend_on_others() {
        const AWAY: u32 = 0x800;
        let make = |id, flags, parent: Option<(u32, u8)>| {
            let enable_parent = parent.map(|(id, flags)| EnableParent { object: Link::new(FormId(id)), flags });
            let mut data = PlacedObject::default();
            data.enable_parent = enable_parent;
            Form { id: FormId(id), flags, data, ..Form::default() }
        };
        let things = [
            make(1, 0, None),
            make(2, AWAY, None),
            make(3, AWAY, Some((1, 0))),
            make(4, 0, Some((1, 1))),
            make(5, 0, Some((2, 0))),
            make(6, 0, Some((2, 1))),
            // Both turn it around.
            make(7, 0, Some((4, 1))),
            // They need each other.
            make(8, 0, Some((9, 0))),
            make(9, 0, Some((8, 0))),
            // What they depend on is not here.
            make(10, 0, Some((100, 0))),
            make(11, 0, Some((100, 1))),
            make(12, Form::<PlacedObject>::DELETED, None),
        ];
        let others = things.iter().map(|thing| (thing.id, thing)).collect();
        let there: Vec<_> = things.iter().filter(|thing| is_there(thing, &others)).map(|thing| thing.id.0).collect();
        assert_eq!(there, [1, 3, 6, 7, 10]);
    }

    #[test]
    fn visitors_start_at_markers() {
        let make = |id, x: f32| {
            let base = Some(Link::new(FormId(id)));
            let mut data = PlacedObject::default();
            (data.base, data.position, data.angle) = (base, Vec3::X * x, Vec3::Z * x);
            Form { data, ..Form::default() }
        };
        let mut things = vec![make(0x32, 1.0), make(0x32, 2.0), make(0x34, 3.0), make(0x3B, 4.0), make(0x900, 5.0)];
        let mut starts = Vec::new();
        while let Some((place, angle)) = start(&things) {
            starts.push((place.x, angle.z));
            things.retain(|thing| thing.data.position != place);
        }
        assert_eq!(starts, [(2.0, 2.0), (1.0, 1.0), (3.0, 3.0), (4.0, 0.0), (5.0, 0.0)]);
    }
}
