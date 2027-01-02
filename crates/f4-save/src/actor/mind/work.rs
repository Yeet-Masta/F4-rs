//! Magic that works on somebody.

use f4_forms::{FormId, magic::Archetype};

use crate::{
    Reader, Writer,
    fields::{Field, Result, fields, kinds},
    reference::Block,
    sky::EffectController,
};

/// An effect that works on somebody.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveEffect {
    /// The magic.
    pub magic: FormId,
    /// Which of its effects.
    pub place: u8,
    /// The number of its [`Archetype`]. If the magic has another one there by now, the effect is gone.
    pub archetype: u32,
    /// What only effects of some archetypes have in front of the rest.
    pub before: Before,
    /// What all effects have.
    pub state: EffectState,
    /// What only effects of some archetypes have behind it.
    pub after: After,
}

fields! {
    /// How an effect is doing. Times are in seconds.
    pub struct EffectState {
        /// How long it has worked.
        pub elapsed: f32,
        /// How strong it is.
        pub magnitude: f32,
        /// How long it works.
        pub duration: f32,
        /// How it is doing. The bits are those of the original.
        pub marks: u32,
        /// Who cast it.
        pub caster: FormId,
        /// On whom it works.
        pub target: FormId,
        /// Magic that keeps it from working.
        pub displaced_by: FormId,
        /// The object whose enchantment it is.
        pub object: FormId,
        /// What is seen of it.
        pub looks: Vec<EffectLook>,
        /// Whether its conditions hold: -1 if it has none.
        pub condition: i32,
        /// The number by which scripts know it.
        pub number: u16,
        /// On whom one sees it.
        pub shown_on: FormId,
        /// From where it was cast: 0 the left hand, 1 the right one, 2 the voice, 3 at once, 4 from nowhere.
        pub hand: u32,
    }

    /// What everything has that is seen of an effect. Times are in seconds.
    pub struct Seen {
        /// How long it stays. If it is negative, it lasts as long as its effect.
        pub lifetime: f32,
        /// How long it has been there.
        pub age: f32,
        /// Whether it was begun.
        pub is_begun: bool,
        /// Its number, by which others find it.
        pub number: u32,
        /// Whether it ended.
        pub is_finished: bool,
        /// Whom it is on.
        pub target: FormId,
        /// What leads it.
        pub controller: EffectController,
    }

    /// A model on somebody.
    pub struct Model {
        /// What it shares with others.
        pub seen: Seen,
        /// What is shown.
        pub art: FormId,
        /// What its animations do.
        pub animation: Block,
        /// The bits are not known yet.
        pub flags: u32,
    }

    /// A glow on somebody.
    pub struct Glow {
        /// What it shares with others.
        pub seen: Seen,
        /// How far it is in its course, in seconds.
        pub progress: f32,
        /// A factor for how strong it is.
        pub strength: f32,
        /// A factor for its size.
        pub scale: f32,
        /// How long it has been seen, in seconds.
        pub seen_for: f32,
        /// The bits are not known yet.
        pub flags: u32,
        /// What somebody wears, if only that glows.
        pub worn: FormId,
        /// Its record.
        pub shader: FormId,
        /// How many others cover it.
        pub covered_by: u32,
    }

    /// What one sees where somebody will be summoned.
    pub struct Placement {
        /// What it shares with others.
        pub seen: Seen,
        /// What is shown.
        pub art: FormId,
        /// Whether its animation is over.
        pub is_complete: bool,
        /// Where it is.
        pub place: [f32; 3],
        /// What its animations do.
        pub animation: Block,
    }

    /// Who obeys because of an effect.
    pub struct Obedience {
        /// Whether they still get up.
        pub is_rising: bool,
        /// Who.
        pub who: FormId,
    }

    /// How a stimpak works.
    pub struct Stimpak {
        /// How much a second value changes, as a part of the first.
        pub weight: f32,
        /// Whether it only brought a companion back to their feet.
        pub helped_up: bool,
    }

    /// How far an effect has grown.
    pub struct Growth {
        /// How strong it has become.
        pub gathered: f32,
        /// How strong it can become.
        pub most: f32,
        /// What is left.
        pub rest: f32,
    }

    /// How slow time is doing.
    pub struct SlowTime {
        /// Variables of a script of the kind that older games had.
        pub script: NoScript,
        /// Whether V.A.T.S. was opened or closed a moment ago, by the numbers of the original.
        pub change: u32,
    }

    /// Who was summoned.
    pub struct Summoning {
        /// Whether there is a place for them.
        pub is_placed: bool,
        /// Whether they have appeared.
        pub has_appeared: bool,
        /// Whether one sees them.
        pub is_shown: bool,
        /// Where.
        pub place: [f32; 3],
        /// How they are turned.
        pub rotation: [f32; 3],
        /// Who it is.
        pub who: FormId,
        /// What shows that they come.
        pub arrival: Option<Placement>,
    }
}

kinds! {
    /// Something that is seen of an effect.
    pub enum EffectLook: u8 {
        /// Something without a look.
        Plain(Seen) = 8,
        /// A model.
        Model(Model) = 9,
        /// A glow.
        Glow(Glow) = 10,
        /// What one sees where somebody will be summoned.
        Placement(Placement) = 11,
    }
}

/// That there are no variables of a script of the kind that older games had.
///
/// This game has no such scripts. What a save would have for one is not known, so that is an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoScript;

impl Field for NoScript {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        if Field::read(reader)? {
            return Err(reader.invalid("an effect with variables of an old script").into());
        }
        Ok(Self)
    }

    fn write(&self, writer: &mut Writer<'_>) {
        false.write(writer);
    }
}

/// What only effects of some archetypes have in front of what all have.
#[derive(Clone, Debug, PartialEq)]
pub enum Before {
    /// Nothing.
    None,
    /// For those that bring somebody back to life.
    Obedience(Obedience),
    /// For those that show a way: the hazards that do so.
    Guide(Vec<FormId>),
}

/// What only effects of some archetypes have behind what all have.
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    /// Nothing.
    None,
    /// For those that change two values: how much the second one changes, as a part of the first.
    Weight(f32),
    /// For stimpaks.
    Stimpak(Stimpak),
    /// For those that grow.
    Growth(Growth),
    /// For scripts.
    Script(NoScript),
    /// For those that slow time.
    SlowTime(SlowTime),
    /// For disguises: whether it works, by the numbers of the original.
    Disguise(u32),
    /// For those that summon somebody.
    Summoning(Box<Summoning>),
}

const REANIMATE: u32 = Archetype::Reanimate as u32;
const PERMANENT_REANIMATE: u32 = Archetype::PermanentReanimate as u32;
const GUIDE: u32 = Archetype::Guide as u32;
const DUAL_VALUE: u32 = Archetype::DualValueModifier as u32;
const ENHANCE_WEAPON: u32 = Archetype::EnhanceWeapon as u32;
const STIMPAK: u32 = Archetype::Stimpak as u32;
const ACCUMULATING: u32 = Archetype::AccumulatingMagnitude as u32;
const SCRIPT: u32 = Archetype::Script as u32;
const SCRIPTED_REFERENCE: u32 = Archetype::SpawnScriptedReference as u32;
const SLOW_TIME: u32 = Archetype::SlowTime as u32;
const DISGUISE: u32 = Archetype::Disguise as u32;
const SUMMON: u32 = Archetype::SummonCreature as u32;

impl Before {
    fn read(archetype: u32, reader: &mut Reader<'_>) -> Result<Self> {
        match archetype {
            REANIMATE | PERMANENT_REANIMATE => Field::read(reader).map(Self::Obedience),
            GUIDE => Field::read(reader).map(Self::Guide),
            _ => Ok(Self::None),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::None => {}
            Self::Obedience(obedience) => obedience.write(writer),
            Self::Guide(hazards) => hazards.write(writer),
        }
    }
}

impl After {
    fn read(archetype: u32, reader: &mut Reader<'_>) -> Result<Self> {
        match archetype {
            DUAL_VALUE | ENHANCE_WEAPON => Field::read(reader).map(Self::Weight),
            STIMPAK => Field::read(reader).map(Self::Stimpak),
            ACCUMULATING => Field::read(reader).map(Self::Growth),
            SCRIPT | SCRIPTED_REFERENCE => Field::read(reader).map(Self::Script),
            SLOW_TIME => Field::read(reader).map(Self::SlowTime),
            DISGUISE => Field::read(reader).map(Self::Disguise),
            SUMMON => Field::read(reader).map(Self::Summoning),
            _ => Ok(Self::None),
        }
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::None => {}
            Self::Weight(weight) => weight.write(writer),
            Self::Stimpak(stimpak) => stimpak.write(writer),
            Self::Growth(growth) => growth.write(writer),
            Self::Script(script) => script.write(writer),
            Self::SlowTime(slow) => slow.write(writer),
            Self::Disguise(sight) => sight.write(writer),
            Self::Summoning(summoning) => summoning.write(writer),
        }
    }
}

impl Field for ActiveEffect {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let (magic, place) = (Field::read(reader)?, Field::read(reader)?);
        let archetype = reader.count()?;
        let length = reader.count()? as usize;
        reader.part(length, |reader| {
            Ok(Self {
                magic,
                place,
                archetype,
                before: Before::read(archetype, reader)?,
                state: Field::read(reader)?,
                after: After::read(archetype, reader)?,
            })
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.magic.write(writer);
        self.place.write(writer);
        writer.count(self.archetype);
        writer.sized(|writer| {
            self.before.write(writer);
            self.state.write(writer);
            self.after.write(writer);
        });
    }
}
