//! What a save has of the effects of somebody.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey};

use super::{ActiveEffect, ActiveEffects, Affected, Condition, Conduct, Marks, Notice, Rules, Work, World};
use crate::{
    conditions::people::magic::Hand,
    magic::effects::saved::{Rest, SavedWork, size_of_count},
};

/// How many bytes the number of a form takes.
const FORM_SIZE: usize = 3;

/// One effect in a save. It has the numbers of everybody in place of their keys.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedEffect {
    /// The magic.
    pub magic: FormId,
    /// Which of its effects.
    pub place: u8,
    /// The number of its [`Archetype`]. If the magic has another one there by now, the effect is gone.
    pub archetype: u32,
    /// What there is to know about it.
    pub state: SavedState,
}

/// How an effect was doing.
#[derive(Clone, Debug, PartialEq)]
pub enum SavedState {
    /// All of it is known.
    Known(Box<KnownState>),
    /// It summoned somebody and something was seen of it, so that nothing says where one ends and the other begins. Or it
    /// has variables of a script, which no plugin of this game can have, or is shorter than it has to be.
    Unread(Vec<u8>),
}

/// How an effect was doing, in the order of the save.
#[derive(Clone, Debug, PartialEq)]
pub struct KnownState {
    /// How long it has worked, in seconds.
    pub elapsed: f32,
    /// How strong it is.
    pub magnitude: f32,
    /// How long it works, in seconds.
    pub duration: f32,
    /// How it is doing.
    pub marks: Marks,
    /// Who cast it.
    pub caster: FormId,
    /// On whom it works.
    pub target: FormId,
    /// Magic that keeps it from working.
    pub displaced_by: FormId,
    /// The object whose enchantment it is.
    pub object: FormId,
    /// How many things are seen of it.
    pub looks: u32,
    /// What they are. This belongs to how magic looks, and stays as it is.
    pub looks_data: Vec<u8>,
    /// Whether its conditions hold: -1 if it has none.
    pub condition: i32,
    /// The number by which scripts know it.
    pub number: u16,
    /// On whom one sees it.
    pub shown_on: FormId,
    /// From where it was cast. 4 is from nowhere.
    pub hand: u32,
    /// What only effects of some archetypes have.
    pub work: SavedWork,
}

impl KnownState {
    /// How many bytes there are of it in front of the looks, apart from what only some archetypes have.
    const SIZE_BEFORE_LOOKS: usize = 4 * 4 + 4 * FORM_SIZE;
    /// How many bytes there are of it behind the looks, apart from what only some archetypes have.
    const SIZE_BEHIND_LOOKS: usize = 4 + 2 + FORM_SIZE + 4;

    /// Reads `size` bytes of a [`Reader`] that ends behind them.
    fn read(reader: &mut Reader<'_>, size: usize, archetype: u32) -> Result<Option<Self>> {
        let begin = reader.left();
        let work = SavedWork::read_first(archetype, reader)?;
        let (elapsed, magnitude, duration) = (reader.read()?, reader.read()?, reader.read()?);
        let marks = Marks::from_bits_retain(reader.read()?);
        let (caster, target, displaced_by, object) = (reader.form()?, reader.form()?, reader.form()?, reader.form()?);
        let looks = reader.count()?;
        let used = begin - reader.left();
        let Some(rest) = size.checked_sub(used + Self::SIZE_BEHIND_LOOKS) else { return Ok(None) };
        let work_size = match SavedWork::rest(archetype, reader.version()) {
            Rest::Size(work_size) => work_size,
            Rest::AtLeast(least) if looks == 0 && rest >= least => rest,
            // Nothing says where the looks end.
            Rest::AtLeast(_) => return Ok(None),
        };
        let Some(looks_size) = rest.checked_sub(work_size) else { return Ok(None) };
        let looks_data = reader.bytes(looks_size)?.to_vec();
        let (condition, number, shown_on, hand) = (reader.read()?, reader.read()?, reader.form()?, reader.read()?);
        let Some(work) = work.read_rest(archetype, reader)? else { return Ok(None) };
        Ok(Some(Self {
            elapsed,
            magnitude,
            duration,
            marks,
            caster,
            target,
            displaced_by,
            object,
            looks,
            looks_data,
            condition,
            number,
            shown_on,
            hand,
            work,
        }))
    }

    fn size(&self) -> usize {
        Self::SIZE_BEFORE_LOOKS
            + size_of_count(self.looks as usize)
            + self.looks_data.len()
            + Self::SIZE_BEHIND_LOOKS
            + self.work.size()
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.work.write_first(writer);
        for number in [self.elapsed, self.magnitude, self.duration] {
            writer.bytes(number.to_le_bytes());
        }
        // Who works in which row is found again.
        writer.bytes((self.marks - Marks::STRONGEST - Marks::TAKES_OVER).bits().to_le_bytes());
        for form in [self.caster, self.target, self.displaced_by, self.object] {
            writer.form(form);
        }
        writer.count(self.looks);
        writer.bytes(&self.looks_data);
        writer.bytes(self.condition.to_le_bytes());
        writer.bytes(self.number.to_le_bytes());
        writer.form(self.shown_on);
        writer.bytes(self.hand.to_le_bytes());
        self.work.write_rest(writer);
    }
}

impl SavedEffect {
    /// Reads the effects of somebody: how many, and then each.
    ///
    /// # Errors
    ///
    /// If there is not enough data.
    pub fn read_all(reader: &mut Reader<'_>) -> Result<Vec<Self>> {
        let count = reader.count()?;
        (0..count).map(|_| Self::read(reader)).collect()
    }

    /// Writes the effects of somebody.
    pub fn write_all(effects: &[Self], writer: &mut Writer<'_>) {
        // Nobody has that many.
        writer.count(u32::try_from(effects.len()).unwrap_or(u32::MAX));
        for effect in effects {
            effect.write(writer);
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let magic = reader.form()?;
        let place = reader.read()?;
        let archetype = reader.count()?;
        let size = reader.count()? as usize;
        let mut ahead = reader.clone();
        let whole = reader.bytes(size)?;
        let known = KnownState::read(&mut ahead, size, archetype)?;
        let state =
            known.map_or_else(|| SavedState::Unread(whole.to_vec()), |known| SavedState::Known(Box::new(known)));
        Ok(Self { magic, place, archetype, state })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        writer.form(self.magic);
        writer.bytes([self.place]);
        writer.count(self.archetype);
        let size = match &self.state {
            SavedState::Known(known) => known.size(),
            SavedState::Unread(data) => data.len(),
        };
        writer.count(u32::try_from(size).unwrap_or(u32::MAX));
        match &self.state {
            SavedState::Known(known) => known.write(writer),
            SavedState::Unread(data) => writer.bytes(data),
        }
    }
}

impl ActiveEffects {
    /// What a save has of them. `id` gives the number of anybody.
    pub fn saved(&self, rules: &Rules<'_>, id: impl Fn(ReferenceKey) -> FormId) -> Vec<SavedEffect> {
        let save = |active: &ActiveEffect| {
            let archetype = rules.parts(active)?.1.base.data.archetype?;
            let state = KnownState {
                elapsed: active.elapsed,
                magnitude: active.magnitude,
                duration: active.duration,
                marks: active.marks,
                caster: active.caster.map_or(FormId(0), |caster| id(caster.into())),
                target: id(active.target),
                displaced_by: active.displaced_by.unwrap_or_default(),
                object: active.object.unwrap_or_default(),
                looks: 0,
                looks_data: Vec::new(),
                condition: match active.condition {
                    Condition::None => -1,
                    Condition::Fails => 0,
                    Condition::Holds => 1,
                },
                number: active.number,
                shown_on: FormId(0),
                hand: active.hand.map_or(NOWHERE, |hand| hand as u32),
                work: SavedWork::of(&active.work, archetype, &id),
            };
            // The game has no magic with more effects.
            let place = u8::try_from(active.place).ok()?;
            Some(SavedEffect {
                magic: active.magic,
                place,
                archetype: archetype as u32,
                state: SavedState::Known(Box::new(state)),
            })
        };
        self.iter().filter_map(|(_, active)| save(active)).collect()
    }

    /// The effects of `whose` from a save. Those whose magic is gone, or has changed what it does, are left out, and
    /// so are those of which not everything is known.
    ///
    /// When everybody is loaded, [`Affected::finish_loading`] has to follow.
    pub fn from_saved(
        saved: &[SavedEffect],
        rules: &Rules<'_>,
        whose: ReferenceKey,
        find: impl Fn(FormId) -> Option<ReferenceKey>,
        find_actor: impl Fn(FormId) -> Option<ActorKey>,
    ) -> Self {
        let mut effects = Self::default();
        for effect in saved {
            let SavedState::Known(state) = &effect.state else { continue };
            let Some(mut active) = ActiveEffect::from_record(effect.magic, effect.place.into(), rules) else {
                continue;
            };
            let archetype = rules.parts(&active).and_then(|(_, effect)| effect.base.data.archetype);
            if archetype.is_none_or(|archetype| archetype as u32 != effect.archetype) {
                continue;
            }
            let some = |form: FormId| (form != FormId(0)).then_some(form);
            active.elapsed = state.elapsed;
            active.magnitude = state.magnitude;
            active.duration = state.duration;
            active.marks = state.marks;
            active.caster = find_actor(state.caster);
            active.target = find(state.target).unwrap_or(whose);
            active.displaced_by = some(state.displaced_by);
            active.object = some(state.object);
            active.condition = match state.condition {
                -1 => Condition::None,
                0 => Condition::Fails,
                _ => Condition::Holds,
            };
            active.number = state.number;
            active.hand = hand_of(state.hand);
            state.work.load(&mut active.work, &find, &find_actor);
            let key = effects.effects.insert(active);
            effects.order.push(key);
        }
        effects
    }
}

/// The source with this number.
fn hand_of(number: u32) -> Option<Hand> {
    [Hand::Left, Hand::Right, Hand::Voice, Hand::Instant].into_iter().find(|&hand| hand as u32 == number)
}

/// The number for an effect that was not cast from any [`Hand`].
const NOWHERE: u32 = 4;

impl<W: World> Affected<'_, W> {
    /// Lets effects from a save go on, when everybody is loaded. Those of which only one works find out which, and
    /// those that are heard all the time are heard again.
    pub fn finish_loading(&mut self) {
        for key in self.effects.keys() {
            if !self.begin_loading_deed(key) {
                continue;
            }
            let Some(active) = self.effects.get(key) else { continue };
            let parts = self.rules.parts(active);
            let is_heard_on =
                parts.is_some_and(|(_, effect)| Conduct::of(&effect.base.data).contains(Conduct::LOOKS_LAST));
            if matches!(&active.work, Work::Values(work) if work.is_in_row()) {
                self.join_row(key);
            }
            if is_heard_on {
                self.notice(key, Notice::Sounds);
            }
            self.finish_loading_deed(key);
        }
    }
}
