//! What is different about cells than their records say.

use std::collections::HashMap;

use f4_forms::{Form, FormId, Link, cell::Cell};

use crate::ownership::Ownership;

/// What can change about a cell. The rest stays in its record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellState {
    /// Bits such as [`Cell::IS_ROOM`].
    pub flags: u16,
    /// Its name.
    pub title: Option<String>,
    /// Whose it is.
    pub ownership: Ownership,
    /// When the player left it last, in hours of the game since its beginning, or 0.
    pub left_at: u32,
}

impl CellState {
    /// A cell as its record says.
    pub fn new(cell: &Cell) -> Self {
        Self {
            flags: cell.flags,
            title: cell.title.clone(),
            ownership: Ownership::from_record(cell.owner.as_ref(), cell.owner_rank),
            left_at: 0,
        }
    }
}

/// The cells that the game came across, by their numbers. They stay when they are not loaded any more.
#[derive(Clone, Debug, Default)]
pub struct CellStates {
    states: HashMap<FormId, CellState>,
}

impl CellStates {
    /// What is known of a cell, if the game came across it.
    pub fn get(&self, cell: Link<Cell>) -> Option<&CellState> {
        self.states.get(&cell.id)
    }

    /// All cells that the game came across, in no order that means something.
    pub fn iter(&self) -> impl Iterator<Item = (Link<Cell>, &CellState)> {
        self.states.iter().map(|(&id, state)| (Link::new(id), state))
    }

    /// What is known of a cell, to change it. It begins as its record says.
    pub fn get_or_add(&mut self, record: &Form<Cell>) -> &mut CellState {
        self.states.entry(record.id).or_insert_with(|| CellState::new(&record.data))
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{Form, FormId, Link, cell};

    use super::{Cell, CellStates};
    use crate::ownership::Who;

    #[test]
    fn cells_begin_as_their_records_say_and_keep_changes() {
        let owner = cell::Ownership { owner: Some(Link::new(FormId(7))), reference: 0, is_no_crime: true };
        let mut record = Form::<Cell> { id: FormId(5), ..Form::default() };
        record.data.title = Some("Home".to_owned());
        record.data.owner = Some(owner);
        record.data.owner_rank = Some(2);
        let mut cells = CellStates::default();
        assert_eq!(cells.get(Link::new(FormId(5))), None);

        let state = cells.get_or_add(&record);
        assert_eq!(state.ownership.owner.map(|owner| owner.who), Some(Who::Base(Link::new(FormId(7)))));
        assert_eq!((state.ownership.rank, state.title.as_deref()), (Some(2), Some("Home")));
        state.title = None;
        assert_eq!(cells.get_or_add(&record).title, None);
    }
}
