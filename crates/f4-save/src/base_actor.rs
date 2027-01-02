//! What changed about the base of an actor.

use f4_forms::FormId;

use crate::{
    BaseActorChanges, Reader, Writer,
    fields::{LongList, Result, Text, fields, read_part, write_part},
    reference::FormFlags,
};

/// What changed about the base of an actor, such as a person.
///
/// A save has it for changed bases, and for those that the game made from a leveled list, with the actor.
/// Each part is there if its bit is, see [`BaseActorChanges`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangedBaseActor {
    /// The flags of the form.
    pub form_flags: Option<FormFlags>,
    /// Levels and the like.
    pub configuration: Option<Configuration>,
    /// Factions, and the ranks in them.
    pub factions: Option<Vec<FactionRank>>,
    /// Spells and the like.
    pub spells: Option<Spells>,
    /// How they behave.
    pub behavior: Option<Behavior>,
    /// What they are called.
    pub name: Option<Text>,
    /// Whether they are female.
    pub is_female: Option<bool>,
    /// Values that the actors with this base begin with.
    pub skills: Option<[u8; 8]>,
    /// Their class.
    pub class: Option<FormId>,
    /// Their race, and the one that they had before.
    pub races: Option<[FormId; 2]>,
    /// What the face looks like.
    pub face: Option<Box<Face>>,
    /// The shape of the body.
    pub body: Option<Body>,
    /// What they wear.
    pub outfit: Option<FormId>,
    /// What they wear in bed.
    pub sleep_outfit: Option<FormId>,
}

fields! {
    /// The `ACBS` of a record.
    pub struct Configuration {
        /// The flags of the record.
        pub flags: u32,
        /// How much more experience they give.
        pub experience_offset: i16,
        /// The level, or a thousandth of it if it follows that of the player.
        pub level: u16,
        /// The lowest and the highest level, if it follows that of the player.
        pub level_range: [u16; 2],
        /// How much they like others from the start.
        pub disposition: u16,
        /// What comes from a template.
        pub from_template: u16,
        /// At how much health they go down.
        pub bleedout: i16,
        /// What was in memory there. It means nothing, and only makes saves come out the same.
        pub unused: [u8; 2],
    }

    /// A faction that an actor belongs to.
    pub struct FactionRank {
        /// The faction.
        pub faction: FormId,
        /// The rank in it. Below 0 they do not belong to it.
        pub rank: i8,
    }

    /// What an actor can cast.
    pub struct Spells {
        /// Spells.
        pub spells: Vec<FormId>,
        /// Leveled spells.
        pub leveled: Vec<FormId>,
        /// Shouts, which the engine still knows.
        pub shouts: Vec<FormId>,
    }

    /// The `AIDT` of a record.
    pub struct Behavior {
        /// Whom they attack.
        pub aggression: u8,
        /// When they flee.
        pub confidence: u8,
        /// How much they do.
        pub energy: u8,
        /// Which crimes they mind.
        pub morality: u8,
        /// Their mood.
        pub mood: u8,
        /// Whom they help.
        pub assistance: u8,
        /// Whether they care for how close others come.
        pub minds_distance: bool,
        /// See [`Configuration::unused`].
        pub unused: u8,
        /// At which distances they warn, and then attack.
        pub distances: [u32; 3],
        /// Whether they never walk up slowly.
        pub no_slow_approach: bool,
        /// See [`Configuration::unused`].
        pub unused_end: [u8; 3],
    }

    /// What a face looks like.
    pub struct Face {
        /// Colors, if they differ from those of the race.
        pub colors: Option<FaceColors>,
        /// Hair, eyes, beard and so on.
        pub parts: Vec<FormId>,
        /// How far morphs are applied.
        pub morphs: Option<LongList<Morph>>,
        /// How regions of the face were moved.
        pub regions: LongList<FaceRegion>,
        /// Make-up, scars and the like.
        pub tints: LongList<Tint>,
    }

    /// The colors of a face.
    pub struct FaceColors {
        /// That of the hair.
        pub hair: FormId,
        /// That of the beard.
        pub beard: FormId,
        /// That of the skin: red, green, blue and opacity.
        pub skin: [u8; 4],
        /// The textures of the face.
        pub textures: FormId,
    }

    /// How far a morph is applied.
    pub struct Morph {
        /// Its number in the race.
        pub number: u32,
        /// How far, where 1 is completely.
        pub amount: f32,
    }

    /// How a region of a face was moved.
    pub struct FaceRegion {
        /// Its number in the race.
        pub number: u32,
        /// How far it was moved, compared with the ends of what is possible.
        pub position: [f32; 3],
        /// How far it was turned, likewise.
        pub rotation: [f32; 3],
        /// How much it grew, likewise.
        pub scale: [f32; 3],
    }

    /// A color or a texture on a face.
    pub struct Tint {
        /// Its number in the race.
        pub number: u16,
        /// The color, if it has one: red, green, blue and opacity.
        pub color: [u8; 4],
        /// How strong it is, from 0 to 1.
        pub strength: f32,
    }

    /// The shape of a body.
    pub struct Body {
        /// How large its regions are.
        pub regions: LongList<f32>,
        /// How thin, muscular and fat it is.
        pub weight: [f32; 3],
    }
}

impl ChangedBaseActor {
    pub(crate) fn read(changes: BaseActorChanges, reader: &mut Reader<'_>) -> Result<Self> {
        let has = |bit| changes.contains(bit);
        Ok(Self {
            form_flags: read_part(reader, has(BaseActorChanges::FORM_FLAGS))?,
            configuration: read_part(reader, has(BaseActorChanges::CONFIGURATION))?,
            factions: read_part(reader, has(BaseActorChanges::FACTIONS))?,
            spells: read_part(reader, has(BaseActorChanges::SPELLS))?,
            behavior: read_part(reader, has(BaseActorChanges::BEHAVIOR))?,
            name: read_part(reader, has(BaseActorChanges::NAME))?,
            is_female: read_part(reader, has(BaseActorChanges::SEX))?,
            skills: read_part(reader, has(BaseActorChanges::SKILLS))?,
            class: read_part(reader, has(BaseActorChanges::CLASS))?,
            races: read_part(reader, has(BaseActorChanges::RACE))?,
            face: read_part(reader, has(BaseActorChanges::FACE))?,
            body: read_part(reader, has(BaseActorChanges::BODY))?,
            outfit: read_part(reader, has(BaseActorChanges::OUTFIT))?,
            sleep_outfit: read_part(reader, has(BaseActorChanges::SLEEP_OUTFIT))?,
        })
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        write_part(&self.form_flags, writer);
        write_part(&self.configuration, writer);
        write_part(&self.factions, writer);
        write_part(&self.spells, writer);
        write_part(&self.behavior, writer);
        write_part(&self.name, writer);
        write_part(&self.is_female, writer);
        write_part(&self.skills, writer);
        write_part(&self.class, writer);
        write_part(&self.races, writer);
        write_part(&self.face, writer);
        write_part(&self.body, writer);
        write_part(&self.outfit, writer);
        write_part(&self.sleep_outfit, writer);
    }
}
