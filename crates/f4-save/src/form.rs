//! What a save says about any changed form, whatever its kind.

use bitflags::bitflags;
use f4_formats::{Result, save::Kind};
use f4_forms::FormId;

use crate::{
    BaseActorChanges, ChangedActor, ChangedObject, Reader, ReferenceChanges, Writer,
    base_actor::ChangedBaseActor,
    cell::ChangedCell,
    faction::{ChangedFaction, ChangedRelationship},
    fields::{self, Field},
    item::{ChangedActivator, ChangedBook, ChangedIngredient, ChangedItem},
    list::{ChangedFormList, ChangedLeveledList, NamingRules},
    location::{ChangedEncounterZone, ChangedLocation},
    projectile::{ChangedHazard, ChangedProjectile},
    quest::{ChangedQuest, QuestNode},
    reference::{FormFlags, check_layout},
    scene::ChangedScene,
};

/// Declares what changed about a kind of forms: parts in the order of the file, each there if its bit is set.
macro_rules! changed {
    ($(#[$about:meta])* pub struct $name:ident if $changes:ident {
        $($(#[$part_about:meta])* pub $part:ident: $type:ty => $bit:ident,)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name { $($(#[$part_about])* pub $part: Option<$type>,)* }

        impl $name {
            pub(crate) fn read(changes: $changes, reader: &mut $crate::Reader<'_>) -> $crate::fields::Result<Self> {
                Ok(Self { $($part: $crate::fields::read_part(reader, changes.contains($changes::$bit))?,)* })
            }

            pub(crate) fn write(&self, writer: &mut $crate::Writer<'_>) {
                $($crate::fields::write_part(&self.$part, writer);)*
            }
        }
    };
}
pub(crate) use changed;

bitflags! {
    /// What can change about a form of which a save has only its flags. The same bit means this for all kinds.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FormChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;

        const _ = !0;
    }

    /// What can change about a class.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ClassChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// The skills that it is good at, which the engine still knows. Nothing is saved for it.
        const TAG_SKILLS = 1 << 1;

        const _ = !0;
    }

    /// What can change about a line of dialogue. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct LineChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// The running game marked it in its record's flags. What for is not known yet.
        const MARKED = 1 << 30;
        /// It was said once.
        const SAID = 1 << 31;

        const _ = !0;
    }

    /// What can change about a note. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct NoteChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// The player read it.
        const READ = 1 << 31;

        const _ = !0;
    }

    /// What can change about a package of a plugin. The bits are all that a save has of it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct PackageChanges: u32 {
        /// The flags of the form. Unlike for other kinds, nothing is saved for it.
        const FORM_FLAGS = 1;
        /// Somebody waits with it.
        const WAITING = 1 << 30;
        /// It never ran.
        const NEVER_RUN = 1 << 31;

        const _ = !0;
    }
}

changed! {
    /// What a save says about forms of which it only has the flags, and of which the bits say the rest.
    pub struct ChangedFlags if FormChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
    }
}

/// What a save says about a form.
#[derive(Clone, Debug, PartialEq)]
pub enum ChangedForm {
    /// An object in the world (`REFR`).
    Object(Box<ChangedObject>),
    /// An actor (`ACHR`).
    Actor(Box<ChangedActor>),
    /// Something that was shot or thrown, or a beam (`PMIS`, `PGRE`, `PBEA`, `PFLA`, `PBAR`, `PCON`, `PARW`).
    Projectile(Box<ChangedProjectile>),
    /// Something dangerous that stays at a place, such as fire (`PHZD`).
    Hazard(Box<ChangedHazard>),
    /// The base of an actor, such as a person (`NPC_`).
    BaseActor(Box<ChangedBaseActor>),
    /// A quest (`QUST`).
    Quest(Box<ChangedQuest>),
    /// Quests of which one is started when something happens (`SMQN`).
    QuestNode(QuestNode),
    /// A scene that plays (`SCEN`).
    Scene(Box<ChangedScene>),
    /// A cell (`CELL`).
    Cell(ChangedCell),
    /// A location (`LCTN`).
    Location(ChangedLocation),
    /// An area with enemies (`ECZN`).
    EncounterZone(ChangedEncounterZone),
    /// A faction (`FACT`).
    Faction(ChangedFaction),
    /// How two people stand to each other (`RELA`).
    Relationship(ChangedRelationship),
    /// A list of forms (`FLST`).
    FormList(ChangedFormList),
    /// A leveled list (`LVLI`, `LVLN`, `LVSP`).
    LeveledList(ChangedLeveledList),
    /// Rules for naming things (`INNR`).
    NamingRules(NamingRules),
    /// Something with a value (`MISC`, `KEYM`, `LIGH`, `AMMO`).
    Item(ChangedItem),
    /// A book (`BOOK`).
    Book(ChangedBook),
    /// An ingredient (`INGR`).
    Ingredient(ChangedIngredient),
    /// Something that can be activated, such as a terminal (`ACTI`, `TACT`, `FURN`, `TERM`).
    Activator(ChangedActivator),
    /// A form of any other kind, such as a line of dialogue or a door. See [`LineChanges`], [`NoteChanges`] and
    /// [`PackageChanges`].
    Flags(ChangedFlags),
    /// A package that the game made (`PACK`). What is in it is not known yet.
    CreatedPackage(Vec<u8>),
}

impl ChangedForm {
    /// Reads all contents of a changed form of this kind. What the bits of `changes` mean depends on the kind, such as
    /// [`BaseActorChanges`] for the base of an actor.
    ///
    /// # Errors
    ///
    /// If the data is broken, or older than [`OLDEST_LAYOUT`](crate::reference::OLDEST_LAYOUT).
    pub fn read(kind: Kind, form: FormId, changes: u32, mut reader: Reader<'_>) -> Result<Self> {
        check_layout(&reader)?;
        let bits = ReferenceChanges::from_bits_retain(changes);
        let tag = kind.tag().0;
        // These two check by themselves that nothing is left.
        match &tag {
            b"REFR" => return ChangedObject::read(form, bits, reader).map(Box::new).map(Self::Object),
            b"ACHR" => return ChangedActor::read(form, bits, reader).map(Box::new).map(Self::Actor),
            _ => {}
        }
        let read = match &tag {
            b"PMIS" | b"PGRE" | b"PBEA" | b"PFLA" | b"PBAR" | b"PCON" | b"PARW" => {
                Self::Projectile(Box::new(ChangedProjectile::read(kind, form, bits, &mut reader)?))
            }
            b"PHZD" => Self::Hazard(Box::new(ChangedHazard::read(form, bits, &mut reader)?)),
            b"NPC_" => Self::BaseActor(Box::new(ChangedBaseActor::read(
                BaseActorChanges::from_bits_retain(changes),
                &mut reader,
            )?)),
            b"QUST" => Self::Quest(Box::new(read_as(ChangedQuest::read, changes, &mut reader)?)),
            b"SMQN" => Self::QuestNode(read_as(QuestNode::read, changes, &mut reader)?),
            b"SCEN" => Self::Scene(Box::new(read_as(ChangedScene::read, changes, &mut reader)?)),
            b"CELL" => Self::Cell(read_as(ChangedCell::read, changes, &mut reader)?),
            b"LCTN" => Self::Location(read_as(ChangedLocation::read, changes, &mut reader)?),
            b"ECZN" => Self::EncounterZone(read_as(ChangedEncounterZone::read, changes, &mut reader)?),
            b"FACT" => Self::Faction(read_as(ChangedFaction::read, changes, &mut reader)?),
            b"RELA" => Self::Relationship(ChangedRelationship::read(form, changes, &mut reader)?),
            b"FLST" => Self::FormList(read_as(ChangedFormList::read, changes, &mut reader)?),
            b"LVLI" | b"LVLN" | b"LVSP" => Self::LeveledList(read_as(ChangedLeveledList::read, changes, &mut reader)?),
            b"INNR" => Self::NamingRules(Field::read(&mut reader)?),
            b"MISC" | b"KEYM" | b"LIGH" | b"AMMO" => Self::Item(read_as(ChangedItem::read, changes, &mut reader)?),
            b"BOOK" => Self::Book(read_as(ChangedBook::read, changes, &mut reader)?),
            b"INGR" => Self::Ingredient(read_as(ChangedIngredient::read, changes, &mut reader)?),
            b"ACTI" | b"TACT" | b"FURN" | b"TERM" => {
                Self::Activator(ChangedActivator::read(kind, changes, &mut reader)?)
            }
            b"PACK" if is_created(form) => Self::CreatedPackage(reader.rest().to_vec()),
            b"PACK" => Self::Flags(ChangedFlags::default()),
            _ => Self::Flags(read_as(ChangedFlags::read, changes, &mut reader)?),
        };
        reader.finish()?;
        Ok(read)
    }

    /// Writes it. Whoever does that also says which bits are set, and each bit needs its part.
    pub fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Object(object) => object.write(writer),
            Self::Actor(actor) => actor.write(writer),
            Self::Projectile(projectile) => projectile.write(writer),
            Self::Hazard(hazard) => hazard.write(writer),
            Self::BaseActor(base) => base.write(writer),
            Self::Quest(quest) => quest.write(writer),
            Self::QuestNode(node) => node.write(writer),
            Self::Scene(scene) => scene.write(writer),
            Self::Cell(cell) => cell.write(writer),
            Self::Location(location) => location.write(writer),
            Self::EncounterZone(zone) => zone.write(writer),
            Self::Faction(faction) => faction.write(writer),
            Self::Relationship(relationship) => relationship.write(writer),
            Self::FormList(list) => list.write(writer),
            Self::LeveledList(list) => list.write(writer),
            Self::NamingRules(rules) => rules.write(writer),
            Self::Item(item) => item.write(writer),
            Self::Book(book) => book.write(writer),
            Self::Ingredient(ingredient) => ingredient.write(writer),
            Self::Activator(activator) => activator.write(writer),
            Self::Flags(flags) => flags.write(writer),
            Self::CreatedPackage(contents) => writer.bytes(contents),
        }
    }
}

/// Whether the game itself made a form, so that there is no record.
pub(crate) fn is_created(form: FormId) -> bool {
    form.0 >> 24 == 0xff
}

/// Reads something whose bits have a type of their own.
fn read_as<C: bitflags::Flags<Bits = u32>, T>(
    read: impl FnOnce(C, &mut Reader<'_>) -> fields::Result<T>,
    changes: u32,
    reader: &mut Reader<'_>,
) -> fields::Result<T> {
    read(C::from_bits_retain(changes), reader)
}

#[cfg(test)]
mod tests {
    use f4_formats::{plugin::Tag, save::Kind};
    use f4_forms::FormId;

    use super::ChangedForm;
    use crate::{
        FormNumbers, LongList, Reader, Text, Writer,
        cell::{Left, Seen},
        faction::People,
        projectile::FlightKind,
        quest::{AliasReference, ObjectiveState, StoryDetail},
        scene::{ActionKind, Phase, Timer},
    };

    const OF_PLUGIN: FormId = FormId(0x0100_0800);
    const CREATED: FormId = FormId(0xff00_0801);
    const GAME_ONLY: u32 = 1 << 31;

    fn kind(tag: &[u8; 4]) -> Kind {
        Kind::from_tag(Tag(*tag)).unwrap()
    }

    /// Reads a form, and checks that it gives the same bytes again, and that no byte can be missing or too many.
    fn read(tag: &[u8; 4], form: FormId, changes: u32, data: &[&[u8]]) -> ChangedForm {
        let data = data.concat();
        let mut numbers = FormNumbers::default();
        let read = |data: &[u8]| ChangedForm::read(kind(tag), form, changes, Reader::new(data, &numbers, 68));
        let changed = read(&data).unwrap();
        assert!(read(&[&data[..], &[0]].concat()).is_err(), "a byte too many");
        if let Some((_, short)) = data.split_last() {
            assert!(read(short).is_err(), "a byte too few");
        }
        let mut writer = Writer::new(&mut numbers);
        changed.write(&mut writer);
        assert_eq!(writer.finish(), data);
        changed
    }

    /// Three bytes for a form of the first plugin.
    const fn form(number: u8) -> [u8; 3] {
        [0x40, 0, number]
    }

    #[test]
    fn a_quest_has_its_parts_in_the_order_of_the_game() {
        let changes = 1 << 1 | 1 << 2 | 1 << 26 | 1 << 27 | 1 << 28 | 1 << 29 | 1 << 31;
        let data: [&[u8]; _] = [
            &[0x11, 0x01],                     // flags
            &2.5f32.to_le_bytes(),             // the delay
            &[2 << 2, 10, 0, 1, 20, 0, 0],     // stage 10, which is done, and 20
            &[1 << 2, 5, 0, 0, 0, 3, 0, 0, 0], // objective 5, which was shown and is completed
            &[0],                              // aliases: the quest runs already
            &[2, 0, 0, 0],                     // two references
            &[7, 0, 0, 0, 0],                  // alias 7, in the world
            &form(0x14),                       //
            &[8, 0, 0, 0, 1],                  // alias 8, made for it
            &[0x80, 0, 1],                     // with this number
            &[form(2), form(3), form(4), form(5)].concat(),
            &[1, 0, 0, 0, 9, 0, 0, 0],    // one location, in alias 9
            &form(6),                     //
            &[1, 3, 0, 0, 0],             // started by event 3
            b"SCPT",                      //
            &[2, 0, 0, 0],                // with two details
            &[3, 0, 0, 0, 0xff, 0, 0, 0], // a number
            &[5, 0, 0, 0],                // and nothing
            &[2, 0, 0, 0, 1 << 2],        // the newest of the sets of texts is 2, and there is one set
            &[2, 0, 0, 0],                // it is that one
            &[1 << 2, 7, 0, 0, 0],        // a name for alias 7
            &form(0x15),                  //
            &[1 << 2],                    // the value of a global
            &form(0x16),                  //
            &4.0f32.to_le_bytes(),        //
            &[20, 0, 1],                  // the journal shows the text 1 of stage 20
            &[1],                         // it ran before
        ];
        let ChangedForm::Quest(quest) = read(b"QUST", OF_PLUGIN, changes, &data) else { panic!("no quest") };
        assert_eq!((quest.flags, quest.delay, quest.ran), (Some(0x111), Some(2.5), Some(true)));
        let stages: Vec<_> = quest.stages.unwrap().iter().map(|stage| (stage.number, stage.is_done)).collect();
        assert_eq!(stages, [(10, true), (20, false)]);
        assert_eq!(quest.objectives.unwrap()[0].state, ObjectiveState::ShownCompleted);

        let aliases = quest.aliases.unwrap();
        let [first, second] = &aliases.references.0[..] else { panic!("{:?}", aliases.references) };
        assert_eq!((first.alias, &first.reference), (7, &AliasReference::InWorld(FormId(0x14))));
        let AliasReference::Created(created) = &second.reference else { panic!("{second:?}") };
        assert_eq!((second.alias, created.reference, created.location_type), (8, FormId(0xff00_0001), FormId(5)));
        assert_eq!((aliases.locations.0[0].alias, aliases.locations.0[0].location), (9, FormId(6)));
        let event = aliases.event.unwrap();
        assert_eq!((&event.kind, event.details.0), (b"SCPT", vec![StoryDetail::Value(0xff), StoryDetail::None]));

        let texts = quest.texts.unwrap();
        let set = &texts.sets[0];
        assert_eq!((texts.newest, set.number, set.journal_stage, set.journal_text), (2, 2, 20, 1));
        assert_eq!((set.names[0].named_after, set.values[0].value), (FormId(0x15), 4.0));
    }

    #[test]
    fn a_timer_of_a_scene_has_its_length_at_the_end() {
        let data: [&[u8]; _] = [
            &[1, 0, 0, 0],                   // the phase
            &[3, 0, 0, 0],                   // three actions
            &[2, 0, 0, 0],                   // a timer
            &1.5f32.to_le_bytes(),           // how long it went on
            &[1, 0, 1, 0],                   // at its end, without its script; active, not done
            &3.0f32.to_le_bytes(),           // how long it goes on
            &[5, 0, 0, 0, 0, 1],             // an answer, which is done
            &[1, 0, 0, 0, 4, 0, 0, 0, 1, 0], // the package 4, which goes on
            &[1, 0, 0, 0, 0, 1, 1],          // one phase
            &[0x10, 0, 0, 0],                // flags
            &[2, 0, 0, 0],                   // who speaks
            &form(0x14),                     // about what
            &[1],                            //
        ];
        let ChangedForm::Scene(scene) = read(b"SCEN", OF_PLUGIN, GAME_ONLY, &data) else { panic!("no scene") };
        let actions = &scene.progress.actions.0;
        let timer = Timer { elapsed: 1.5, is_end_reached: true, is_script_done: false, length: 3.0 };
        assert_eq!((&actions[0].kind, actions[0].is_active), (&ActionKind::Timer(timer), true));
        assert_eq!((&actions[1].kind, actions[1].is_done), (&ActionKind::Answer, true));
        assert_eq!(actions[2].kind, ActionKind::Packages(4));
        assert_eq!(scene.progress.phases.0, [Phase { is_end_reached: false, is_script_done: true, is_active: true }]);
        assert_eq!((scene.progress.flags, scene.progress.speaker, scene.progress.target), (0x10, 2, FormId(0x14)));
    }

    #[test]
    fn a_face_is_read_after_the_race() {
        let changes = 1 << 11 | 1 << 24 | 1 << 25;
        let region: Vec<u8> = (1..=9u8).flat_map(|number| f32::from(number).to_le_bytes()).collect();
        let data: [&[u8]; _] = [
            &[1],                                              // female
            &[form(1), form(2)].concat(),                      // the races
            &[1],                                              // colors
            &[form(3), form(4)].concat(),                      //
            &[10, 20, 30, 40],                                 // of the skin
            &form(5),                                          //
            &[1 << 2],                                         // one part
            &form(6),                                          //
            &[1, 1, 0, 0, 0, 0xe9, 3, 0, 0, 0, 0, 0, 0x3f],    // the morph 1001 by a half
            &[1, 0, 0, 0, 7, 0, 0, 0],                         // the region 7
            &region,                                           //
            &[1, 0, 0, 0, 8, 1, 1, 2, 3, 4, 0, 0, 0x80, 0x3f], // the tint 264
        ];
        let ChangedForm::BaseActor(person) = read(b"NPC_", OF_PLUGIN, changes, &data) else { panic!("nobody") };
        let face = person.face.unwrap();
        let colors = face.colors.unwrap();
        assert_eq!((colors.beard, colors.skin, colors.textures), (FormId(4), [10, 20, 30, 40], FormId(5)));
        let morphs = face.morphs.unwrap().0;
        assert_eq!((morphs[0].number, morphs[0].amount), (1001, 0.5));
        let region = &face.regions.0[0];
        assert_eq!((region.position, region.scale), ([1.0, 2.0, 3.0], [7.0, 8.0, 9.0]));
        assert_eq!((face.tints.0[0].number, face.tints.0[0].strength), (264, 1.0));
    }

    #[test]
    fn a_cell_says_where_it_is_if_it_was_left() {
        const LEFT: u32 = 1 << 30;
        let cell = |changes, data: &[&[u8]]| match read(b"CELL", OF_PLUGIN, changes, data) {
            ChangedForm::Cell(cell) => cell,
            other => panic!("{other:?}"),
        };
        let left = cell(LEFT | 1 << 29, &[&[3, 0], &[0xfe, 5], &[9, 0, 0, 0]]).left;
        let Some(Left::Outdoors(near)) = left else { panic!("{left:?}") };
        assert_eq!((near.world, near.cell, near.time), (3, [-2, 5], 9));
        let left = cell(LEFT | 1 << 28, &[&[3, 0], &[0xfe, 0xff, 200, 0], &[9, 0, 0, 0]]).left;
        let Some(Left::OutdoorsFar(far)) = left else { panic!("{left:?}") };
        assert_eq!(far.cell, [-2, 200]);

        // Indoors, what was seen is a list, and outdoors it is one grid.
        let sections = [&[2 << 2][..], &[0xff, 1], &[0x11; 32], &[0, 0], &[0x22; 32]].concat();
        for (changes, start) in [(LEFT, &[9, 0, 0, 0][..]), (0, &[])] {
            let indoors = cell(GAME_ONLY | changes, &[start, &sections]);
            let Some(Seen::Indoors(seen)) = indoors.seen else { panic!("{indoors:?}") };
            assert_eq!((seen.len(), seen[0].place, seen[1].seen), (2, [-1, 1], [0x2222_2222; 8]));
        }
        // Nothing but the size says that this one is outdoors.
        assert_eq!(cell(GAME_ONLY, &[&[4; 32]]).seen, Some(Seen::Outdoors([0x0404_0404; 8])));
        let cell = cell(GAME_ONLY | 1 << 2 | 1 << 3, &[&[0; 32], &[1, 0], b"A", &form(7)]);
        assert_eq!((cell.name, cell.owner), (Some(Text(Box::from(&b"A"[..]))), Some(FormId(7))));
    }

    #[test]
    fn a_grenade_follows_what_it_hit() {
        let place = [&form(0x3c)[..], &[0; 24], &[3], &form(0x0f)].concat();
        let floats = |numbers: &[f32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
        let impact: [&[u8]; _] = [
            &floats(&[1.0, 2.0, 3.0, 0.0, 0.0, 1.0]), // where, and the direction of the surface
            &form(1),                                 // the material
            &[0xff, 0xff, 0xff, 0xff],                // no limb
            &[1, 2, 0, 1, 0],                         // it did what it does, to the body 1 of 2
            &form(2),                                 // of this
            &[4, 0, 0, 0, 2, 0, 0, 0],                // it bounced off
            &[0],                                     //
            &floats(&[16.0]),                         // the mark
            &[1, 0],                                  //
            &[7, 0, 0, 0],                            // the part of the shape
        ];
        let data: [&[u8]; _] = [
            &place,
            &[0, 1, 0, 0, 0, 0, 0, 0],                          // flags
            &floats(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]), // from the power to the timer for blinking
            &form(3),                                           // the weapon
            &[0xff; 4],                                         //
            &form(4),                                           // the ammunition
            &[0; 4],                                            //
            &[form(5), form(6)].concat(),                       // who shot, at whom
            &floats(&[0.0, 1.0, 0.0]),                          // where to
            &floats(&[100.0]),                                  // how far it flew
            &floats(&[1.0, 0.0, 0.0, 0.0]),                     // not turned
            &floats(&[9.0, 8.0, 7.0, 1.0]),                     // where it is at what it hit
            &[0xff; 4],                                         // nobody to blame
            &[1 << 2],                                          // one impact
            &impact.concat(),                                   //
            &floats(&[10.0, 11.0, 12.0]),                       // how fast
            &form(7),                                           // the explosion
            &floats(&[1.0]),                                    // the size
            &[0; 3],                                            // no spell
            &[4, 0, 0, 0],                                      //
            &[0xff; 4],                                         //
            &[0; 3],                                            //
        ];
        let ChangedForm::Projectile(grenade) = read(b"PGRE", CREATED, 0, &data) else { panic!("no grenade") };
        let (flight, kind) = grenade.flight.unwrap();
        assert_eq!((flight.flags, kind), (0x100, FlightKind::Grenade));
        assert_eq!((flight.power, flight.range, flight.speed_factor, flight.blink_timer), (1.0, 2.0, 3.0, 8.0));
        assert_eq!((flight.weapon.stack, flight.shooter, flight.cause), (u32::MAX, FormId(5), -1));
        assert_eq!((flight.offset.rotation, flight.offset.translation), ([1.0, 0.0, 0.0, 0.0], [9.0, 8.0, 7.0]));
        let impact = &flight.impacts[0];
        assert_eq!((impact.body_count, impact.body, impact.result, impact.shape_part), (2, 1, 2, 7));
        assert_eq!((flight.velocity, flight.explosion), ([10.0, 11.0, 12.0], FormId(7)));

        // A wall is as wide as the number at the end says.
        let wall = [&data.concat()[..], &floats(&[64.0])].concat();
        let ChangedForm::Projectile(wall) = read(b"PBAR", CREATED, 0, &[&wall]) else { panic!("no wall") };
        assert_eq!(wall.flight.unwrap().1, FlightKind::Barrier(64.0));
    }

    #[test]
    fn a_projectile_ends_where_something_is_not_known() {
        // A place, and then a list of extra data with something that has no meaning.
        let place = [&form(0x3c)[..], &[0; 24], &[3], &form(0x0f)].concat();
        for tag in [b"PGRE", b"PHZD"] {
            let data = [&place[..], &[1 << 2, 0xfe, 1, 2, 3]].concat();
            let numbers = FormNumbers::default();
            let read = ChangedForm::read(kind(tag), CREATED, GAME_ONLY, Reader::new(&data, &numbers, 68)).unwrap();
            let (reference, is_known) = match &read {
                ChangedForm::Projectile(projectile) => (&projectile.reference, projectile.flight.is_some()),
                ChangedForm::Hazard(hazard) => (&hazard.reference, hazard.danger.is_some()),
                other => panic!("{other:?}"),
            };
            assert_eq!(reference.unread.as_ref().unwrap().contents, [1 << 2, 0xfe, 1, 2, 3]);
            assert!(!is_known);
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            read.write(&mut writer);
            assert_eq!(writer.finish(), data);
        }
    }

    #[test]
    fn a_faction_has_its_flags_behind_its_reactions() {
        let data: [&[u8]; _] = [
            &[1 << 2],
            &form(9),
            &[0xff, 0xff, 0xff, 0xff, 2, 0, 0, 0],
            &[0x41, 0, 0, 0],
            &[5, 0, 0, 0, 6, 0, 0, 0],
            &(-1.5f32).to_le_bytes(),
            &f32::MAX.to_le_bytes(),
            &[30, 0, 0, 0],
        ];
        let changes = 1 << 1 | 1 << 2 | 1 << 30 | 1 << 31;
        let ChangedForm::Faction(faction) = read(b"FACT", OF_PLUGIN, changes, &data) else { panic!("no faction") };
        let reaction = &faction.reactions.unwrap()[0];
        assert_eq!((reaction.other, reaction.modifier, reaction.in_combat), (FormId(9), -1, 2));
        let crimes = faction.crimes.unwrap();
        assert_eq!((crimes.violent, crimes.other, crimes.resisted_arrest), (5, 6, -1.5));
        assert_eq!((faction.flags, faction.restocked), (Some(0x41), Some(30)));
    }

    #[test]
    fn who_made_a_form_can_decide_what_is_saved() {
        let people = [form(1), form(2), form(3)].concat();
        let level = [4, 0, 0, 0x80];
        let ChangedForm::Relationship(created) = read(b"RELA", CREATED, 1 << 1, &[&people, &level]) else {
            panic!("no relationship")
        };
        assert_eq!(created.people, Some(People { people: [FormId(1), FormId(2)], association: FormId(3) }));
        assert_eq!(created.level, Some(0x8000_0004));
        let ChangedForm::Relationship(of_plugin) = read(b"RELA", OF_PLUGIN, 1 << 1, &[&level]) else {
            panic!("no relationship")
        };
        assert_eq!(of_plugin.people, None);

        // Of packages, only those of the game have something.
        let numbers = FormNumbers::default();
        let read = |form, data: &[u8]| ChangedForm::read(kind(b"PACK"), form, 1, Reader::new(data, &numbers, 68));
        assert_eq!(read(CREATED, &[1, 2, 3]).unwrap(), ChangedForm::CreatedPackage(vec![1, 2, 3]));
        assert!(read(OF_PLUGIN, &[]).is_ok());
        assert!(read(OF_PLUGIN, &[0; 6]).is_err());
    }

    #[test]
    fn lists_count_in_three_ways() {
        let ChangedForm::FormList(list) = read(b"FLST", OF_PLUGIN, GAME_ONLY, &[&[2, 0, 0, 0], &form(1), &form(2)])
        else {
            panic!("no list")
        };
        assert_eq!(list.added, Some(LongList(vec![FormId(1), FormId(2)])));
        let leveled = read(b"LVLI", OF_PLUGIN, GAME_ONLY, &[&[1], &form(1), &[10, 0, 3, 0]]);
        let ChangedForm::LeveledList(leveled) = leveled else { panic!("no list") };
        let entry = &leveled.added.unwrap().0[0];
        assert_eq!((entry.form, entry.level, entry.count), (FormId(1), 10, 3));
        // These do not need a bit.
        let ChangedForm::NamingRules(rules) = read(b"INNR", OF_PLUGIN, 0, &[&[1 << 2], &form(1)]) else {
            panic!("no rules")
        };
        assert_eq!(rules.sources, [FormId(1)]);
    }

    #[test]
    fn a_leveled_list_has_room_for_as_many_entries_as_a_byte_counts() {
        use crate::{
            fields::Field,
            list::{AddedEntries, AddedEntry},
        };
        let entry = AddedEntry { form: FormId(1), level: 1, count: 1 };
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        AddedEntries(vec![entry; 300]).write(&mut writer);
        let data = writer.finish();
        assert_eq!((data[0], data.len()), (255, 1 + 255 * 7));
    }

    #[test]
    fn things_have_what_their_kind_saves() {
        let value = 250i32.to_le_bytes();
        let ChangedForm::Item(item) = read(b"MISC", OF_PLUGIN, 0b110, &[&value]) else { panic!("no item") };
        assert_eq!(item.value, Some(250));
        // Either bit says that the flags of a book are there, which are there once.
        for bits in [1 << 5, 1 << 6, 1 << 5 | 1 << 6] {
            let ChangedForm::Book(book) = read(b"BOOK", OF_PLUGIN, 0b10 | bits, &[&value, &[8]]) else {
                panic!("no book")
            };
            assert_eq!((book.value, book.flags), (Some(250), Some(8)));
        }
        let ChangedForm::Activator(speaker) = read(b"TACT", OF_PLUGIN, 1 << 2 | 1 << 23, &[&[1, 0], b"A", &form(5)])
        else {
            panic!("no activator")
        };
        assert_eq!(speaker.speaker, Some(FormId(5)));
        // Other activators do not know who speaks, and a door not even its name.
        read(b"TERM", OF_PLUGIN, 1 << 2 | 1 << 23, &[&[1, 0], b"A"]);
        read(b"DOOR", OF_PLUGIN, 0b110, &[]);
        read(b"INFO", OF_PLUGIN, GAME_ONLY | 1 << 30, &[]);
    }

    #[test]
    fn what_has_no_meaning_is_an_error() {
        let numbers = FormNumbers::default();
        let read = |tag, changes, data: &[u8], layout| {
            ChangedForm::read(kind(tag), OF_PLUGIN, changes, Reader::new(data, &numbers, layout))
        };
        assert!(read(b"QUST", 1 << 29, &[1 << 2, 1, 0, 0, 0, 5, 0, 0, 0], 68).is_ok());
        assert!(read(b"QUST", 1 << 29, &[1 << 2, 1, 0, 0, 0, 6, 0, 0, 0], 68).is_err(), "the state of an objective");
        let scene = |kind| [&[0; 4][..], &[1, 0, 0, 0], &[kind, 0, 0, 0, 0, 0], &[0; 4 + 4 + 4 + 3 + 1]].concat();
        assert!(read(b"SCEN", GAME_ONLY, &scene(5), 68).is_ok());
        assert!(read(b"SCEN", GAME_ONLY, &scene(7), 68).is_err(), "the kind of an action");
        assert!(read(b"FLST", GAME_ONLY, &[0xff, 0xff, 0xff, 0xff, 0], 68).is_err(), "the length of a list");
        assert!(read(b"DOOR", 0, &[], 66).is_ok());
        assert!(read(b"DOOR", 0, &[], 65).is_err(), "a layout that is too old");
    }
}
