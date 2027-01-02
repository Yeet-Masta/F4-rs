//! The meshes that the editor joined from things of a cell, and which of them still show what is there.
//!
//! A cell has several of them, and each thing is in one at most. Whoever draws one leaves out the things in it.
//!
//! - **None of the cell is used** if a plugin made something in them newer than the meshes are. [`history`] says so, by the
//!   rule of the original.
//! - **One of them is not used** if a thing in it is not where it was then, or is gone, or if its file is missing. Then the
//!   things in it are drawn one by one. The original goes on drawing the mesh, so that one sees what is not there.

pub mod history;
pub mod shapes;

use std::collections::{HashMap, HashSet};

use f4_forms::{
    cell::Cell,
    form::{Form, FormId},
    load_order::{Plugin, Slot},
};

use self::history::Standing;

/// A joined mesh, and what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedMesh {
    /// Its file.
    pub path: String,
    /// The things that one sees in it.
    pub things: Vec<FormId>,
}

/// The joined meshes that show a cell as it is now.
///
/// `is_as_recorded` says whether a thing is there, and stands as the last plugin says that has it.
pub fn usable(
    cell: &Form<Cell>,
    standing: &Standing,
    plugins: &[Plugin],
    is_as_recorded: impl Fn(FormId) -> bool,
) -> Vec<JoinedMesh> {
    let Standing::Usable { changed } = standing else { return Vec::new() };
    let Some(folder) = folder(cell.id, plugins) else { return Vec::new() };
    let combined = &cell.data.combined;
    let mut things: HashMap<u32, Vec<FormId>> = HashMap::new();
    for (thing, &mesh) in &combined.references {
        things.entry(mesh).or_default().push(thing.id);
    }
    let mut used = HashSet::new();
    let meshes = combined.meshes.iter().filter(|&&mesh| used.insert(mesh)).filter_map(|mesh| {
        // Without anything in it, nobody can say whether it shows what is there.
        let things = things.remove(mesh)?;
        let is_as_made = |&thing: &FormId| !changed.contains(&thing) && is_as_recorded(thing);
        let path = || format!(r"{folder}\{:08X}_{mesh:08X}_OC.nif", cell.id.0 & LOWER_DIGITS);
        things.iter().all(is_as_made).then(|| JoinedMesh { path: path(), things })
    });
    meshes.collect()
}

/// The part of a form's number that does not depend on the load order.
const LOWER_DIGITS: u32 = 0xff_ffff;

/// The folder with the joined meshes of a cell. Those of the first plugin have none of their own.
fn folder(cell: FormId, plugins: &[Plugin]) -> Option<String> {
    const FOLDER: &str = r"Meshes\PreCombined";
    let is_maker = |plugin: &&Plugin| match plugin.slot {
        Slot::Normal(place) => cell.0 >> 24 == u32::from(place),
        Slot::Small(place) => cell.0 >> 12 == 0xfe000 | u32::from(place),
    };
    let maker = plugins.iter().find(is_maker)?;
    Some(if maker.slot == Slot::Normal(0) { FOLDER.to_owned() } else { format!(r"{FOLDER}\{}", maker.name) })
}

#[cfg(test)]
mod tests {
    use f4_forms::{Link, load_order::LoadOrder};

    use super::*;
    use crate::testing::order;

    fn cell(id: u32) -> Form<Cell> {
        let mut data = Cell::default();
        data.combined.meshes = vec![0xA, 0xB, 0xB, 0xC];
        let things = [(0x810, 0xA), (0x811, 0xA), (0x812, 0xB), (0x813, 0xD)];
        data.combined.references = things.map(|(id, mesh)| (Link::new(FormId(id)), mesh)).into();
        Form { id: FormId(id), data, ..Form::default() }
    }

    /// The last digits of the meshes that are used, and how many things are in each.
    fn used(standing: &Standing, gone: u32) -> Vec<(String, usize)> {
        let order: LoadOrder = order();
        let meshes = usable(&cell(0x800), standing, order.plugins(), |thing| thing.0 != gone);
        meshes.into_iter().map(|mesh| (mesh.path, mesh.things.len())).collect()
    }

    #[test]
    fn a_mesh_is_used_if_all_in_it_is_as_it_was() {
        let path = |mesh| format!(r"Meshes\PreCombined\00000800_0000000{mesh}_OC.nif");
        let [first, second] = [(path("A"), 2), (path("B"), 1)];
        let as_made = Standing::Usable { changed: HashSet::new() };
        // Nothing is known to be in C, and there is no mesh D.
        assert_eq!(used(&as_made, 0), [first.clone(), second.clone()]);
        assert_eq!(used(&as_made, 0x811), std::slice::from_ref(&second));
        assert_eq!(used(&as_made, 0x812), std::slice::from_ref(&first));
        assert_eq!(used(&Standing::Usable { changed: [FormId(0x810)].into() }, 0), [second]);
        assert_eq!(used(&Standing::OutOfDate, 0), []);
    }

    #[test]
    fn meshes_are_in_the_folder_of_the_plugin_that_made_the_cell() {
        let as_made = Standing::Usable { changed: HashSet::new() };
        let meshes = usable(&cell(0x0100_0800), &as_made, order().plugins(), |_| true);
        assert_eq!(meshes[0].path, r"Meshes\PreCombined\second.esm\00000800_0000000A_OC.nif");
        assert_eq!(usable(&cell(0x0700_0800), &as_made, order().plugins(), |_| true), []);
    }
}
