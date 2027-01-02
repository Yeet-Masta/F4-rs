//! Where in a plugin the record of a piece of land is, for who writes one.

use f4_formats::plugin::GroupKind;

use super::Land;
use crate::FormId;

impl Land {
    /// Whether a group of a plugin is the one that the land of a cell has to be in, or one around it if `counts_outer`.
    ///
    /// `has_cell` says whether the record of the cell belongs in a group. It is only asked about those that are not of a
    /// single cell. The first two digits of the cell's number do not count, as they are others in each load order.
    pub fn belongs_in(
        cell: FormId,
        group: GroupKind,
        counts_outer: bool,
        has_cell: impl FnOnce(GroupKind) -> bool,
    ) -> bool {
        /// The part of a number that is not about the plugin.
        const OWN: u32 = 0x00ff_ffff;
        let is_of_cell = |number: u32| number & OWN == cell.0 & OWN;
        match group {
            GroupKind::CellTemporary(number) => is_of_cell(number),
            GroupKind::Cell(number) => counts_outer && is_of_cell(number),
            GroupKind::CellPersistent(_) => false,
            GroupKind::Type(_)
            | GroupKind::World(_)
            | GroupKind::InteriorBlock(_)
            | GroupKind::InteriorSubBlock(_)
            | GroupKind::ExteriorBlock { .. }
            | GroupKind::ExteriorSubBlock { .. }
            | GroupKind::Topic(_)
            | GroupKind::Quest(_) => counts_outer && has_cell(group),
        }
    }

    /// The next group on the way to the land of a cell, to be made inside of `outer`. Nothing if the way does not go
    /// through `outer`, or if the land itself comes next. `sub_block` is the group that the record of the cell is in.
    pub fn next_group(cell: FormId, sub_block: GroupKind, outer: GroupKind) -> Option<GroupKind> {
        match outer {
            GroupKind::InteriorSubBlock(_) | GroupKind::ExteriorSubBlock { .. } => {
                (outer == sub_block).then_some(GroupKind::Cell(cell.0))
            }
            GroupKind::Cell(number) => (number == cell.0).then_some(GroupKind::CellTemporary(cell.0)),
            GroupKind::Type(_)
            | GroupKind::World(_)
            | GroupKind::InteriorBlock(_)
            | GroupKind::ExteriorBlock { .. }
            | GroupKind::Topic(_)
            | GroupKind::CellPersistent(_)
            | GroupKind::CellTemporary(_)
            | GroupKind::Quest(_) => None,
        }
    }
}
