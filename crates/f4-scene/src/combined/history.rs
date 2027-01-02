//! Whether the joined meshes of a cell still count after all plugins that change it.

use std::{collections::HashSet, mem::take};

use f4_formats::{
    Result,
    plugin::{self, GroupKind, Item, Items, Record, Tag},
};
use f4_forms::{
    cell::Cell,
    form::{Form, FormId, FormType},
    land::Land,
    load_order::Plugin,
    record::Origin,
};

/// What plugins did to the things in joined meshes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Something changed after they were made, so that none of the cell is used.
    OutOfDate,
    /// They are used.
    Usable {
        /// What a plugin has that comes after the one that made them, although it says that this is older. The original
        /// does not notice that.
        changed: HashSet<FormId>,
    },
}

impl Standing {
    /// Goes through all plugins with their contents, in their order. Each can have made meshes for the `cell` anew, or
    /// changed something in them.
    ///
    /// Days decide, as the editor counts them. What is newer than the meshes, or has no day, makes them out of date if it
    /// is land or is in one of them. That counts only if it has the same plugin as the cell in the highest digits of its
    /// number. A plugin that others cannot build on also does so if it changes the cell and does not say a day for the
    /// meshes: that is what editors write that do not make them.
    ///
    /// # Errors
    ///
    /// If a plugin is broken where it has the cell.
    pub fn of<'a>(plugins: impl IntoIterator<Item = (&'a Plugin, &'a [u8])>, cell: FormId) -> Result<Self> {
        let mut history = History {
            cell,
            form: None,
            is_maker: false,
            is_out_of_date: false,
            changed: HashSet::new(),
            late: Vec::new(),
        };
        let mut is_last_master = true;
        for (plugin, data) in plugins {
            let (_, items) = plugin::read(data)?;
            history.is_maker = false;
            let found = visit(items, data, plugin, cell, &mut |written| history.add(&written, plugin))?;
            if found {
                is_last_master = is_master(plugin);
            }
        }
        Ok(history.end(is_last_master))
    }
}

/// What can be newer than joined meshes.
#[derive(Clone, Copy)]
enum Touched {
    Land,
    Thing(FormId),
}

/// Something that a plugin has in a cell, or the cell itself.
struct Written<'r, 'a> {
    record: &'r Record<'a>,
    /// The day when somebody last changed it, as the editor counts them, or 0.
    date: u16,
    /// Whether it is only there while the cell is.
    is_temporary: bool,
}

struct History {
    cell: FormId,
    /// The cell as the plugins until now have it.
    form: Option<Form<Cell>>,
    /// Whether the meshes came with the plugin that is read now.
    is_maker: bool,
    is_out_of_date: bool,
    changed: HashSet<FormId>,
    /// What the original reads only when somebody comes to a room, after all plugins, with its days.
    late: Vec<(u16, Touched)>,
}

impl History {
    fn add(&mut self, written: &Written<'_, '_>, plugin: &Plugin) -> Result<()> {
        let &Written { record, date, is_temporary } = written;
        if record.tag == Cell::TAG {
            return self.add_cell(record, plugin);
        }
        let Some(touched) = touched(record, plugin) else { return Ok(()) };
        let is_room = self.form.as_ref().is_some_and(|form| form.data.is_room());
        if is_room && is_temporary && is_master(plugin) {
            self.late.push((date, touched));
        } else {
            self.compare(date, touched);
        }
        if let (false, Touched::Thing(thing)) = (self.is_maker, touched) {
            self.changed.insert(thing);
        }
        Ok(())
    }

    /// Takes what a plugin says about the cell. It can have made the meshes anew.
    fn add_cell(&mut self, record: &Record<'_>, plugin: &Plugin) -> Result<()> {
        /// Flag of a record that only exists for what is in the cell.
        const PARTIAL: u32 = 0x4000;
        if record.flags & PARTIAL != 0 && self.form.is_some() {
            return Ok(());
        }
        let origin = Origin { plugin, texts: None };
        let old = self.form.take().map(|mut form| {
            if self.is_out_of_date {
                form.data.combined = Default::default();
            }
            form
        });
        let (form, _) = Form::<Cell>::read(record, origin, old.as_ref())?;
        let combined = &form.data.combined;
        let none = Default::default();
        let old = old.as_ref().map_or(&none, |old| &old.data.combined);
        // Most plugins that change a cell have a copy of the same lists.
        let has_new_lists = (&old.meshes, &old.references) != (&combined.meshes, &combined.references);
        self.is_out_of_date &= !has_new_lists;
        self.is_maker = has_new_lists || old.date < combined.date;
        if self.is_maker {
            self.changed.clear();
        }
        self.form = Some(form);
        Ok(())
    }

    /// Looks whether something is newer than the meshes and matters for them.
    fn compare(&mut self, date: u16, touched: Touched) {
        /// The digits that say which plugin a form is from.
        const PLUGIN: u32 = 0xff00_0000;
        let Some(form) = &self.form else { return };
        let combined = &form.data.combined;
        let is_newer = combined.date != 0 && (date == 0 || combined.date < date);
        let matters = match touched {
            Touched::Land => true,
            Touched::Thing(id) => {
                let is_known = id.link().is_some_and(|link| combined.references.contains_key(&link));
                is_known && (id.0 ^ self.cell.0) & PLUGIN == 0
            }
        };
        self.is_out_of_date |= is_newer && matters;
    }

    fn end(mut self, is_last_master: bool) -> Standing {
        for (date, touched) in take(&mut self.late) {
            self.compare(date, touched);
        }
        let has_no_date = self.form.as_ref().is_none_or(|form| form.data.combined.date == 0);
        if self.is_out_of_date || (!is_last_master && has_no_date) {
            return Standing::OutOfDate;
        }
        Standing::Usable { changed: self.changed }
    }
}

/// What a record is about, if that matters for joined meshes. Where people can walk does not.
fn touched(record: &Record<'_>, plugin: &Plugin) -> Option<Touched> {
    const PLACED: [&[u8; 4]; 10] =
        [b"REFR", b"ACHR", b"PMIS", b"PARW", b"PGRE", b"PBEA", b"PFLA", b"PCON", b"PBAR", b"PHZD"];
    if record.tag == Land::TAG {
        return Some(Touched::Land);
    }
    PLACED.contains(&&record.tag.0).then(|| Touched::Thing(plugin.form_id(record.id)))
}

/// Gives the record of a cell in a plugin to `see`, and then those of what is in it. Says whether there is one.
fn visit(
    mut items: Items<'_>,
    data: &[u8],
    plugin: &Plugin,
    cell: FormId,
    see: &mut impl FnMut(Written<'_, '_>) -> Result<()>,
) -> Result<bool> {
    let mut found = false;
    loop {
        let start = data.len() - items.left();
        let Some(item) = items.next().transpose()? else { return Ok(found) };
        match item {
            Item::Record(record) if record.tag == Cell::TAG && plugin.form_id(record.id) == cell => {
                found = true;
                see(Written { record: &record, date: date(&data[start..]), is_temporary: false })?;
            }
            Item::Record(_) => {}
            Item::Group(group) => {
                let end = data.len() - items.left();
                let inner = &data[end - group.items.left()..end];
                match group.kind {
                    GroupKind::Cell(id) if plugin.form_id(id) == cell => see_all(group.items, inner, false, see)?,
                    GroupKind::Type(Tag(tag)) if !matches!(&tag, b"CELL" | b"WRLD") => {}
                    GroupKind::Cell(_)
                    | GroupKind::CellPersistent(_)
                    | GroupKind::CellTemporary(_)
                    | GroupKind::Topic(_)
                    | GroupKind::Quest(_) => {}
                    GroupKind::Type(_)
                    | GroupKind::World(_)
                    | GroupKind::InteriorBlock(_)
                    | GroupKind::InteriorSubBlock(_)
                    | GroupKind::ExteriorBlock { .. }
                    | GroupKind::ExteriorSubBlock { .. } => found |= visit(group.items, inner, plugin, cell, see)?,
                }
            }
        }
    }
}

/// Gives all records in the group of a cell to `see`, of which `data` has the bytes.
fn see_all(
    mut items: Items<'_>,
    data: &[u8],
    is_temporary: bool,
    see: &mut impl FnMut(Written<'_, '_>) -> Result<()>,
) -> Result<()> {
    loop {
        let start = data.len() - items.left();
        match items.next().transpose()? {
            None => return Ok(()),
            Some(Item::Record(record)) if record.flags & Record::IGNORED == 0 => {
                see(Written { record: &record, date: date(&data[start..]), is_temporary })?;
            }
            Some(Item::Record(_)) => {}
            Some(Item::Group(group)) => {
                let end = data.len() - items.left();
                let is_temporary = matches!(group.kind, GroupKind::CellTemporary(_));
                see_all(group.items.clone(), &data[end - group.items.left()..end], is_temporary, see)?;
            }
        }
    }
}

/// The day in the head of a record.
fn date(record: &[u8]) -> u16 {
    const PLACE: usize = 16;
    record.get(PLACE..).and_then(<[u8]>::first_chunk).map_or(0, |&bytes| u16::from_le_bytes(bytes))
}

/// Whether other plugins may build on this one.
fn is_master(plugin: &Plugin) -> bool {
    let extension = plugin.name.rsplit_once('.').map_or("", |(_, extension)| extension);
    plugin.header.master || ["esm", "esl"].iter().any(|master| extension.eq_ignore_ascii_case(master))
}

#[cfg(test)]
mod tests;
