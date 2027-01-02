//! What a save has of an effect beside that what all effects have.

use f4_formats::Result;
use f4_forms::{FormId, magic::Archetype};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{Deed, Growth, Obedience, Sight, SlowTime, Summoning};
use crate::magic::active::{ValueKind, ValueWork, Work};

/// How many bytes the number of a form takes.
const FORM_SIZE: usize = 3;

/// How many bytes there are of somebody who was summoned, apart from what shows that they come.
const ALL_OF_SUMMONING: usize = 3 + 2 * 12 + FORM_SIZE + 1;

/// How many bytes a [count](Writer::count) takes.
pub(in crate::magic) fn size_of_count(count: usize) -> usize {
    match count {
        0..0x40 => 1,
        0x40..0x4000 => 2,
        _ => 4,
    }
}

/// What only effects of some archetypes have in a save.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SavedWork {
    /// Nothing.
    #[default]
    None,
    /// How much a second value changes, as a part of the first.
    Weight(f32),
    /// The same for a stimpak, and whether it only brought a companion back to their feet.
    Stimpak(f32, bool),
    /// How far an effect has grown.
    Growth(Growth),
    /// Whether there are variables of a script of the kind that older games had. This game has no such scripts, so there
    /// never are any.
    Script,
    /// The same, and how slow time is doing.
    SlowTime(SlowTime),
    /// Whether a disguise works.
    Disguise(Sight),
    /// Who obeys, and whether they still get up.
    Obedience {
        /// Who.
        who: FormId,
        /// Whether they get up.
        is_rising: bool,
    },
    /// The hazards that show a way.
    Guide(Vec<FormId>),
    /// Who was summoned.
    Summoning {
        /// How far that is. Who it is stands in `who`.
        state: Summoning,
        /// Who it is.
        who: FormId,
        /// What shows that they come, if there still is something. This belongs to how magic looks, and stays as it is.
        arrival: Option<Vec<u8>>,
    },
}

/// How much of an effect in a save comes behind what all effects have.
pub(in crate::magic) enum Rest {
    /// This many bytes.
    Size(usize),
    /// As many as there are, but at least this many. Who was summoned is saved with what shows it.
    AtLeast(usize),
}

/// The archetype with this number, if it saves something of its own.
fn saving(archetype: u32) -> Option<Archetype> {
    const SAVE_MORE: [Archetype; 11] = [
        Archetype::DualValueModifier,
        Archetype::EnhanceWeapon,
        Archetype::Stimpak,
        Archetype::AccumulatingMagnitude,
        Archetype::Script,
        Archetype::SpawnScriptedReference,
        Archetype::Reanimate,
        Archetype::PermanentReanimate,
        Archetype::SummonCreature,
        Archetype::SlowTime,
        Archetype::Guide,
    ];
    let all = SAVE_MORE.into_iter().chain([Archetype::Disguise]);
    all.into_iter().find(|&other| other as u32 == archetype)
}

/// The first version whose saves know whether a stimpak helped somebody up.
const HAS_HELPED_UP: u8 = 29;
/// The first version whose saves know whether V.A.T.S. was opened or closed a moment ago.
const HAS_AIMING: u8 = 12;
/// The first version whose saves have the hazards that show a way.
const HAS_GUIDES: u8 = 52;

impl SavedWork {
    /// Reads what comes in front of that what all effects have.
    pub(in crate::magic) fn read_first(archetype: u32, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(match saving(archetype) {
            Some(Archetype::Reanimate | Archetype::PermanentReanimate) => {
                let is_rising = reader.read::<u8>()? != 0;
                Self::Obedience { who: reader.form()?, is_rising }
            }
            Some(Archetype::Guide) if reader.version() >= HAS_GUIDES => {
                let count = reader.count()?;
                Self::Guide((0..count).map(|_| reader.form()).collect::<Result<_>>()?)
            }
            _ => Self::None,
        })
    }

    /// How much there is behind what all have.
    pub(in crate::magic) fn rest(archetype: u32, version: u8) -> Rest {
        Rest::Size(match saving(archetype) {
            Some(Archetype::SummonCreature) => return Rest::AtLeast(ALL_OF_SUMMONING),
            Some(Archetype::DualValueModifier | Archetype::EnhanceWeapon | Archetype::Disguise) => 4,
            Some(Archetype::Stimpak) if version >= HAS_HELPED_UP => 5,
            Some(Archetype::Stimpak) => 4,
            Some(Archetype::AccumulatingMagnitude) => 12,
            Some(Archetype::Script | Archetype::SpawnScriptedReference) => 1,
            Some(Archetype::SlowTime) if version >= HAS_AIMING => 5,
            Some(Archetype::SlowTime) => 1,
            _ => 0,
        })
    }

    /// Reads what comes behind it, which is all that is left. Nothing if it cannot be understood.
    pub(in crate::magic) fn read_rest(self, archetype: u32, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        let version = reader.version();
        Ok(Some(match saving(archetype) {
            Some(Archetype::DualValueModifier | Archetype::EnhanceWeapon) => Self::Weight(reader.read()?),
            Some(Archetype::Disguise) => Self::Disguise(Sight::from_number(reader.read()?)),
            Some(Archetype::Stimpak) => {
                Self::Stimpak(reader.read()?, version >= HAS_HELPED_UP && reader.read::<u8>()? != 0)
            }
            Some(Archetype::AccumulatingMagnitude) => {
                Self::Growth(Growth { gathered: reader.read()?, most: reader.read()?, rest: reader.read()? })
            }
            Some(Archetype::Script | Archetype::SpawnScriptedReference | Archetype::SlowTime)
                if reader.read::<u8>()? != 0 =>
            {
                return Ok(None);
            }
            Some(Archetype::SlowTime) => {
                let change = if version >= HAS_AIMING { reader.read()? } else { 0 };
                Self::SlowTime(SlowTime::from_number(change))
            }
            Some(Archetype::Script | Archetype::SpawnScriptedReference) => Self::Script,
            Some(Archetype::SummonCreature) => Self::read_summoning(reader)?,
            _ => self,
        }))
    }

    fn read_summoning(reader: &mut Reader<'_>) -> Result<Self> {
        fn flag(reader: &mut Reader<'_>) -> Result<bool> {
            Ok(reader.read::<u8>()? != 0)
        }
        fn vector(reader: &mut Reader<'_>) -> Result<Vec3> {
            Ok(Vec3::new(reader.read()?, reader.read()?, reader.read()?))
        }
        let (is_placed, has_appeared, is_shown) = (flag(reader)?, flag(reader)?, flag(reader)?);
        let (place, rotation) = (vector(reader)?, vector(reader)?);
        let who = reader.form()?;
        let is_arriving = flag(reader)?;
        let place = Some(place).filter(|&place| place != Vec3::ZERO);
        let state = Summoning { place, rotation, who: None, is_placed, has_appeared, is_shown, is_arriving };
        let arrival = if is_arriving { Some(reader.bytes(reader.left())?.to_vec()) } else { None };
        Ok(Self::Summoning { state, who, arrival })
    }

    /// How many bytes it takes.
    pub(in crate::magic) fn size(&self) -> usize {
        match self {
            Self::None => 0,
            Self::Weight(_) | Self::Disguise(_) => 4,
            Self::Stimpak(..) | Self::SlowTime(_) => 5,
            Self::Growth(_) => 12,
            Self::Script => 1,
            Self::Obedience { .. } => 1 + FORM_SIZE,
            Self::Guide(hazards) => size_of_count(hazards.len()) + hazards.len() * FORM_SIZE,
            Self::Summoning { arrival, .. } => ALL_OF_SUMMONING + arrival.as_ref().map_or(0, Vec::len),
        }
    }

    /// Writes what comes in front.
    pub(in crate::magic) fn write_first(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Obedience { who, is_rising } => {
                writer.bytes([u8::from(*is_rising)]);
                writer.form(*who);
            }
            Self::Guide(hazards) => {
                writer.count(u32::try_from(hazards.len()).unwrap_or(u32::MAX));
                hazards.iter().for_each(|&hazard| writer.form(hazard));
            }
            _ => {}
        }
    }

    /// Writes what comes behind.
    pub(in crate::magic) fn write_rest(&self, writer: &mut Writer<'_>) {
        let floats = |writer: &mut Writer<'_>, numbers: &[f32]| {
            numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        };
        match self {
            Self::None | Self::Obedience { .. } | Self::Guide(_) => {}
            Self::Weight(weight) => floats(writer, &[*weight]),
            Self::Stimpak(weight, helped_up) => {
                floats(writer, &[*weight]);
                writer.bytes([u8::from(*helped_up)]);
            }
            Self::Growth(growth) => floats(writer, &[growth.gathered, growth.most, growth.rest]),
            Self::Script => writer.bytes([0]),
            Self::SlowTime(slow) => {
                writer.bytes([0]);
                writer.bytes(slow.number().to_le_bytes());
            }
            Self::Disguise(sight) => writer.bytes((*sight as u32).to_le_bytes()),
            Self::Summoning { state, who, arrival } => {
                writer.bytes([state.is_placed, state.has_appeared, state.is_shown].map(u8::from));
                floats(writer, &state.place.unwrap_or_default().to_array());
                floats(writer, &state.rotation.to_array());
                writer.form(*who);
                writer.bytes([u8::from(arrival.is_some())]);
                writer.bytes(arrival.as_deref().unwrap_or_default());
            }
        }
    }

    /// What a save has of the work of an effect. `id` gives the number of anybody and anything.
    ///
    /// What shows that somebody comes is not saved here, as it belongs to how magic looks. After loading, they come
    /// without it.
    pub(in crate::magic) fn of(work: &Work, archetype: Archetype, id: impl Fn(ReferenceKey) -> FormId) -> Self {
        let person = |who: Option<ActorKey>| who.map_or(FormId(0), |who| id(who.into()));
        match work {
            Work::Values(ValueWork { kind, .. }) => match *kind {
                ValueKind::Dual { weight, .. } | ValueKind::Enchants { weight, .. } => Self::Weight(weight),
                ValueKind::Stimpak { weight, helped_up } => Self::Stimpak(weight, helped_up),
                ValueKind::Grows(growth) => Self::Growth(growth),
                ValueKind::Plain
                | ValueKind::Strongest { .. }
                | ValueKind::Absorbs
                | ValueKind::Damage(_)
                | ValueKind::Jetpack(_) => Self::None,
            },
            Work::Deed(deed) => match deed {
                Deed::Plain if matches!(archetype, Archetype::Script | Archetype::SpawnScriptedReference) => {
                    Self::Script
                }
                Deed::Plain | Deed::Light(_) | Deed::Cloak(_) | Deed::Hazard(_) | Deed::Telekinesis(_) => Self::None,
                Deed::SlowTime(slow) => Self::SlowTime(*slow),
                Deed::Disguise(sight) => Self::Disguise(*sight),
                Deed::Obedience(Obedience { who, is_rising }) => {
                    Self::Obedience { who: person(*who), is_rising: *is_rising }
                }
                Deed::Guide(hazards) => Self::Guide(hazards.iter().map(|&hazard| id(hazard)).collect()),
                Deed::Summoning(state) => {
                    let who = person(state.who);
                    let state = Summoning { who: None, is_arriving: false, ..*state };
                    Self::Summoning { state, who, arrival: None }
                }
            },
        }
    }

    /// Gives an effect back what it remembered.
    pub(in crate::magic) fn load(
        &self,
        work: &mut Work,
        find: impl Fn(FormId) -> Option<ReferenceKey>,
        find_actor: impl Fn(FormId) -> Option<ActorKey>,
    ) {
        match (self, work) {
            (Self::Weight(saved), Work::Values(work)) => {
                if let ValueKind::Dual { weight, .. } | ValueKind::Enchants { weight, .. } = &mut work.kind {
                    *weight = *saved;
                }
            }
            (&Self::Stimpak(weight, helped_up), Work::Values(work)) => {
                work.kind = ValueKind::Stimpak { weight, helped_up };
            }
            (&Self::Growth(growth), Work::Values(work)) => work.kind = ValueKind::Grows(growth),
            (Self::SlowTime(slow), Work::Deed(deed)) => *deed = Deed::SlowTime(*slow),
            (Self::Disguise(sight), Work::Deed(deed)) => *deed = Deed::Disguise(*sight),
            (&Self::Obedience { who, is_rising }, Work::Deed(deed)) => {
                *deed = Deed::Obedience(Obedience { who: find_actor(who), is_rising });
            }
            (Self::Guide(hazards), Work::Deed(deed)) => {
                *deed = Deed::Guide(hazards.iter().filter_map(|&hazard| find(hazard)).collect());
            }
            (Self::Summoning { state, who, .. }, Work::Deed(deed)) => {
                *deed = Deed::Summoning(Summoning { who: find_actor(*who), ..*state });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_save::FormNumbers;

    use super::*;

    const LATEST: u8 = 68;

    /// Writes what one effect has of its own, and reads it again.
    fn write_and_read(saved: &SavedWork, archetype: Archetype, version: u8) -> Option<SavedWork> {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        saved.write_first(&mut writer);
        saved.write_rest(&mut writer);
        let bytes = writer.finish();
        assert_eq!(bytes.len(), saved.size(), "{archetype:?}");
        let mut reader = Reader::new(&bytes, &numbers, version);
        let first = SavedWork::read_first(archetype as u32, &mut reader).unwrap();
        match SavedWork::rest(archetype as u32, version) {
            Rest::Size(size) => assert_eq!(size, reader.left(), "{archetype:?}"),
            Rest::AtLeast(size) => assert!(size <= reader.left(), "{archetype:?}"),
        }
        first.read_rest(archetype as u32, &mut reader).unwrap()
    }

    #[test]
    fn everything_comes_back_from_a_save() {
        let who = FormId(0x1_2345);
        let state = Summoning {
            place: Some(Vec3::new(1.0, 2.0, 3.0)),
            rotation: Vec3::Z,
            who: None,
            is_placed: true,
            has_appeared: false,
            is_shown: true,
            is_arriving: true,
        };
        let here = Summoning { is_arriving: false, ..state };
        let all = [
            (Archetype::DualValueModifier, SavedWork::Weight(0.5)),
            (Archetype::EnhanceWeapon, SavedWork::Weight(2.0)),
            (Archetype::Stimpak, SavedWork::Stimpak(0.25, true)),
            (Archetype::AccumulatingMagnitude, SavedWork::Growth(Growth { gathered: 1.0, most: 50.0, rest: 0.5 })),
            (Archetype::Script, SavedWork::Script),
            (Archetype::SlowTime, SavedWork::SlowTime(SlowTime { is_aiming: false, change: Some(false) })),
            (Archetype::Disguise, SavedWork::Disguise(Sight::Unseen)),
            (Archetype::Reanimate, SavedWork::Obedience { who, is_rising: true }),
            (Archetype::Guide, SavedWork::Guide(vec![who; 0x41])),
            (Archetype::SummonCreature, SavedWork::Summoning { state: here, who, arrival: None }),
            (Archetype::SummonCreature, SavedWork::Summoning { state, who, arrival: Some(vec![7; 9]) }),
            (Archetype::Light, SavedWork::None),
        ];
        for (archetype, saved) in all {
            assert_eq!(write_and_read(&saved, archetype, LATEST).as_ref(), Some(&saved));
        }
    }

    #[test]
    fn variables_of_old_scripts_are_not_understood() {
        let numbers = FormNumbers::default();
        let mut reader = Reader::new(&[1, 0, 0], &numbers, LATEST);
        assert_eq!(SavedWork::None.read_rest(Archetype::Script as u32, &mut reader).unwrap(), None);
    }
}
