//! What things in the world are made of.
//!
//! An [`Assembly`] says which parts a weapon, armor, a person or furniture has. Nearly all things of a kind with templates
//! have one, and get it when they come into the world: [`References::assemble`]. Scripts put other parts on and take
//! them off. Parts that lie around by themselves have a rank instead: [`References::rank_loose_part`].
//!
//! The numbers that parts change are not kept. [`MadeWeapon`](f4_forms::instance::MadeWeapon) and its like make them anew.
//! Only the name is, as saves have it: [`Item::name_after_parts`].

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Forms, Link,
    draw::Conditions,
    instance::{Assembler, Assembly, Attached, Buildable, Wanted},
    item::MiscItem,
    part::Part,
};
use f4_save::ReferenceChanges;

use crate::{
    ReferenceKey, References,
    item::{GivenName, Item, NameSource},
};

/// What came of taking a part off something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detached {
    /// It is off. Parts that were on it stay where they are.
    Done,
    /// There is no such part on it.
    NoSuchPart,
    /// It never had any parts.
    NoParts,
}

impl References {
    /// The parts that something is made of.
    pub fn assembly(&self, key: ReferenceKey) -> Option<&Assembly> {
        self.extra.assemblies.get(key)
    }

    /// Puts something together that came into the world, and says whether it got its parts now. It has none if its form
    /// has no templates, and keeps those that it has.
    ///
    /// `conditions` are those of the leveled list that it comes from. Without any, it is made from a template that is
    /// the default. A save changes things after this.
    pub fn assemble(
        &mut self,
        key: ReferenceKey,
        conditions: &Conditions,
        assembler: &Assembler<'_>,
        random: &mut Random,
    ) -> bool {
        let forms = assembler.draw.forms;
        let Some(object) = self.base(key).filter(|_| !self.extra.assemblies.contains_key(key)) else { return false };
        let wanted = if *conditions == Conditions::default() { Wanted::Default } else { Wanted::Fitting };
        let made =
            Buildable::find(forms, object).and_then(|object| assembler.choose(object, conditions, wanted, random));
        let Some(made) = made else { return false };
        self.set_assembly(key, object, made, forms);
        true
    }

    /// Puts a part on something, and says whether it stays there. A part that was at the same place goes, and so does
    /// all that has no place any more. Nothing stays on something that has no places for parts.
    pub fn attach_part(&mut self, key: ReferenceKey, part: Attached, forms: &Forms) -> bool {
        let Some(object) = self.base(key) else { return false };
        let Some(buildable) = Buildable::find(forms, object) else { return false };
        let mut assembly = self.extra.assemblies.get(key).cloned().unwrap_or_default();
        let is_on = assembly.attach(part, buildable, forms);
        self.set_assembly(key, object, assembly, forms);
        is_on
    }

    /// Takes a part off something, wherever it is. If it is there more than once, the first one.
    pub fn detach_part(&mut self, key: ReferenceKey, part: Link<Part>, forms: &Forms) -> Detached {
        let Some((object, mut assembly)) = self.base(key).zip(self.extra.assemblies.get(key).cloned()) else {
            return Detached::NoParts;
        };
        if !assembly.detach_anywhere(part) {
            return Detached::NoSuchPart;
        }
        self.set_assembly(key, object, assembly, forms);
        Detached::Done
    }

    /// Takes all parts off something, and says whether it had any. As in the original, it keeps the name that it has.
    pub fn detach_all_parts(&mut self, key: ReferenceKey) -> bool {
        let had_parts = self.extra.assemblies.remove(key).is_some();
        if had_parts {
            self.note_parts(key);
        }
        had_parts
    }

    /// Decides how good something is that came into the world, if it is a loose part. `level` is that of its place.
    pub fn rank_loose_part(&mut self, key: ReferenceKey, level: u16, assembler: &Assembler<'_>, random: &mut Random) {
        let Some(part) = self.base(key).and_then(|object| loose_part(object, assembler.draw.forms)) else { return };
        // The original takes the level as a number with a sign, and then that as one without.
        let level = i32::from(level.cast_signed()).cast_unsigned();
        self.extra.part_ranks.insert(key, assembler.loose_rank(part, level, random).into());
        self.note_parts(key);
    }

    fn base(&self, key: ReferenceKey) -> Option<FormId> {
        self.get(key)?.base.map(|base| base.id)
    }

    fn set_assembly(&mut self, key: ReferenceKey, object: FormId, assembly: Assembly, forms: &Forms) {
        let mut item = self.extra.items.get(key).cloned().unwrap_or_default();
        item.name_after_parts(object, &assembly, forms);
        if item == Item::default() {
            self.extra.items.remove(key);
        } else {
            self.extra.items.insert(key, item);
        }
        self.extra.assemblies.insert(key, assembly);
        self.note_parts(key);
    }

    /// Notes that the parts of something have to be saved.
    fn note_parts(&mut self, key: ReferenceKey) {
        if let Some(reference) = self.get_mut(key) {
            reference.changes |= ReferenceChanges::GAME_ONLY;
        }
    }
}

impl Item {
    /// Names it after its parts, or as its base if they give it no name. What somebody wrote, or a quest or a message
    /// gave it, stays.
    pub fn name_after_parts(&mut self, object: FormId, assembly: &Assembly, forms: &Forms) {
        let is_kept = |name: &GivenName| name.is_from_quest() || matches!(name.source, NameSource::Written(_));
        if self.name.as_ref().is_some_and(is_kept) {
            return;
        }
        match assembly.name_for(object, forms) {
            Some(name) => self.name.get_or_insert_default().source = NameSource::OfParts(name),
            None => self.name = None,
        }
    }
}

/// The part that an item is, if it is a loose one. Of several parts with the same item, the last one counts.
pub fn loose_part(object: FormId, forms: &Forms) -> Option<&Form<Part>> {
    let item: &Form<MiscItem> = forms.misc_items.get(object)?;
    if item.flags & IS_LOOSE_PART == 0 {
        return None;
    }
    forms.parts.iter().rfind(|part| part.data.loose_item.is_some_and(|loose| loose.id == object))
}

/// The flag of the record of an item that is a loose part.
const IS_LOOSE_PART: u32 = 1 << 7;

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_formats::plugin::Header;
    use f4_forms::{
        FormId, Forms, Link,
        added::AddedEntries,
        draw::{Conditions, Draw, DrawSettings, Levels},
        instance::{Assembler, Attached, PartSettings},
        load_order::{Plugin, Slot},
    };
    use f4_save::ReferenceChanges;

    use super::Detached;
    use crate::{
        Reference, ReferenceKey, References,
        item::{Item, NameSource},
    };

    const GRIP: u32 = 0x800;
    const GUN: u32 = 0x801;
    const SHORT: u32 = 0x802;
    const LONG: u32 = 0x803;
    const LOOSE_LONG: u32 = 0x804;
    const JUNK: u32 = 0x805;

    /// A gun that is made with a short grip and is called "Old Gun" then, and a long grip, which can be a loose part.
    fn forms() -> Forms {
        let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
        let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
        let record = |tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]| {
            let data = fields.concat();
            [&tag[..], &numbers(&[data.len() as u32, flags, id, 0, 131]), &data].concat()
        };
        let part = || field(b"DATA", &[&numbers(&[0, 0])[..], &[0, 0], b"NONE\0\0", &numbers(&[GRIP, 0, 0])].concat());
        // One part and no changes, no parent, and the part itself: at the first place, and not optional.
        let template = [&numbers(&[1, 0, 0])[..], &[0xff, 0xff, 1, 0, 0, 0], &numbers(&[SHORT]), &[0, 0, 0]].concat();
        let gun = [
            field(b"OBTE", &numbers(&[1])),
            field(b"FULL", b"Old Gun\0"),
            field(b"OBTS", &template),
            field(b"STOP", &[]),
            field(b"APPR", &numbers(&[GRIP])),
        ];
        const IS_LOOSE_PART: u32 = 1 << 7;
        let records = [
            record(b"TES4", 0, 0, &[]),
            record(b"KYWD", GRIP, 0, &[field(b"TNAM", &numbers(&[2]))]),
            record(b"OMOD", SHORT, 0, &[part()]),
            record(b"OMOD", LONG, 0, &[part(), field(b"LNAM", &numbers(&[LOOSE_LONG]))]),
            record(b"MISC", LOOSE_LONG, IS_LOOSE_PART, &[]),
            record(b"MISC", JUNK, 0, &[]),
            record(b"WEAP", GUN, 0, &gun),
        ];
        let slot = Slot::Normal(0);
        let plugin = Plugin { name: String::new(), header: Header::default(), slot, masters: Vec::new() };
        let mut forms = Forms::default();
        forms.load(&plugin, &records.concat(), None).unwrap();
        forms
    }

    fn with_assembler<R>(forms: &Forms, action: impl FnOnce(&Assembler<'_>) -> R) -> R {
        let draw = Draw {
            forms,
            added: &AddedEntries::default(),
            globals: &|_| None,
            settings: DrawSettings::default(),
            special_keyword: None,
            player_level: 1,
            is_limited_to_player: false,
            levels: Levels::OfList,
        };
        action(&Assembler { draw: &draw, settings: PartSettings::default() })
    }

    fn add(references: &mut References, id: u32, base: u32) -> ReferenceKey {
        let mut reference = Reference::object(FormId(id));
        reference.base = Some(Link::new(FormId(base)));
        references.add(reference).unwrap()
    }

    fn assemble(references: &mut References, key: ReferenceKey, forms: &Forms) -> bool {
        with_assembler(forms, |assembler| {
            references.assemble(key, &Conditions::default(), assembler, &mut Random::new(1))
        })
    }

    fn parts(references: &References, key: ReferenceKey) -> Vec<u32> {
        references.assembly(key).unwrap().parts.iter().map(|attached| attached.part.id.0).collect()
    }

    fn name(references: &References, key: ReferenceKey) -> Option<&NameSource> {
        references.extra.items.get(key)?.name.as_ref().map(|name| &name.source)
    }

    fn part(part: u32) -> Attached {
        Attached { part: Link::new(FormId(part)), index: 0, rank: 1, is_disabled: false }
    }

    #[test]
    fn things_get_their_parts_once() {
        let forms = forms();
        let mut references = References::default();
        let [gun, junk] = [(1, GUN), (2, JUNK)].map(|(id, base)| add(&mut references, id, base));
        assert!(assemble(&mut references, gun, &forms));
        assert_eq!(parts(&references, gun), [SHORT]);
        assert_eq!(name(&references, gun), Some(&NameSource::OfParts("Old Gun".to_owned())));
        assert!(references.get(gun).unwrap().changes.contains(ReferenceChanges::GAME_ONLY));

        references.attach_part(gun, part(LONG), &forms);
        assert!(!assemble(&mut references, gun, &forms));
        assert_eq!(parts(&references, gun), [LONG]);

        assert!(!assemble(&mut references, junk, &forms));
        assert!(references.assembly(junk).is_none() && references.get(junk).unwrap().changes.is_empty());
    }

    #[test]
    fn parts_come_and_go() {
        let forms = forms();
        let mut references = References::default();
        let [gun, junk] = [(1, GUN), (2, JUNK)].map(|(id, base)| add(&mut references, id, base));
        assert_eq!(references.detach_part(gun, Link::new(FormId(SHORT)), &forms), Detached::NoParts);
        assert!(references.attach_part(gun, part(SHORT), &forms));
        assert_eq!(references.detach_part(gun, Link::new(FormId(LONG)), &forms), Detached::NoSuchPart);
        assert_eq!(references.detach_part(gun, Link::new(FormId(SHORT)), &forms), Detached::Done);
        // It had some, and that stays.
        assert!(parts(&references, gun).is_empty());
        assert!(references.detach_all_parts(gun) && !references.detach_all_parts(gun));
        assert!(!references.attach_part(junk, part(SHORT), &forms));
    }

    #[test]
    fn a_name_that_somebody_wrote_stays() {
        let forms = forms();
        let mut references = References::default();
        let gun = add(&mut references, 1, GUN);
        assemble(&mut references, gun, &forms);
        references.item_mut(gun).unwrap().rename("Bess");
        references.attach_part(gun, part(LONG), &forms);
        assert_eq!(name(&references, gun), Some(&NameSource::Written("Bess".to_owned())));

        // Without its template it has no name from its parts.
        let mut item = Item::default();
        let assembly = references.assembly(gun).unwrap().clone();
        item.name_after_parts(FormId(GUN), &assembly, &forms);
        assert!(item.name.is_some());
        item.name_after_parts(FormId(GUN), &f4_forms::instance::Assembly { template: None, ..assembly }, &forms);
        assert_eq!(item.name, None);
    }

    #[test]
    fn loose_parts_are_better_at_higher_levels() {
        let forms = forms();
        let mut references = References::default();
        let [loose, junk] = [(1, LOOSE_LONG), (2, JUNK)].map(|(id, base)| add(&mut references, id, base));
        let random = &mut Random::new(5);
        let mut ranks = |level| {
            let ranks = (0..200).map(|_| {
                with_assembler(&forms, |assembler| references.rank_loose_part(loose, level, assembler, random));
                references.extra.part_ranks[loose]
            });
            let ranks: std::collections::BTreeSet<_> = ranks.collect();
            ranks.into_iter().collect::<Vec<_>>()
        };
        // Parts are better every five levels, and there are four ranks.
        assert_eq!([4, 5, 14, 100].map(&mut ranks), [vec![1], vec![1, 2], vec![1, 2, 3], vec![1, 2, 3, 4]]);
        with_assembler(&forms, |assembler| references.rank_loose_part(junk, 50, assembler, random));
        assert!(!references.extra.part_ranks.contains_key(junk));
    }

    #[test]
    fn nothing_is_left_of_what_goes() {
        let forms = forms();
        let mut references = References::default();
        let gun = add(&mut references, 1, GUN);
        assemble(&mut references, gun, &forms);
        references.remove(gun);
        assert!(references.extra.assemblies.is_empty() && references.extra.items.is_empty());
    }
}
