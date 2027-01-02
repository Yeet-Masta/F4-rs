//! Crimes in saves.
//!
//! A save has those that are in the [list](Crimes), by kind. What is left out is what the loot is worth and weighs, and
//! whether a faction took the crime over from another one.

use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, ownership::Who};

use super::{Crime, CrimeKind, Crimes, Date, Now};

/// How many lists of crimes a save has. There is one more than there are kinds, and it is empty.
const LISTS: usize = CrimeKind::ALL.len() + 1;

/// The first version of saves that says whether everything was done that follows from a crime.
const SAYS_SETTLED: u8 = 27;
/// The first version that has the day on which it happened.
const HAS_DAY: u8 = 34;

/// The part [`Processes`](f4_save::Part::Processes) of a save: the crimes, and when others speak about the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedCrimes {
    /// Seconds until somebody can say something again about what the player does.
    pub action_comment: f32,
    /// The same for things that the player knocks over.
    pub knock_comment: f32,
    /// Counts down to the next time when the game forgets old crimes, in seconds.
    pub update: f32,
    /// The number of the next crime.
    pub next_number: u32,
    /// The crimes by kind, in the order of [`CrimeKind::ALL`]. The last list is for a kind that does not exist.
    pub lists: [Vec<SavedCrime>; LISTS],
}

/// A crime, as a save has it. Forms are 0 if there is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedCrime {
    /// How many still need it: one for each witness, and for each alarm because of it.
    pub users: u32,
    /// Its kind, by its place in [`CrimeKind::ALL`].
    pub kind: u32,
    /// See [`Crime::is_reported`].
    pub is_reported: bool,
    /// How many things were taken.
    pub loot_count: u32,
    /// See [`Crime::number`].
    pub number: u32,
    /// See [`Crime::guards_respond`].
    pub guards_respond: bool,
    /// The date, as [`packed`] gives it.
    pub date: u32,
    /// When it happened, in seconds from the moment of saving.
    pub time: f32,
    /// See [`Crime::target`].
    pub target: FormId,
    /// See [`Crime::criminal`].
    pub criminal: FormId,
    /// What was taken.
    pub loot: FormId,
    /// See [`Crime::owner`].
    pub owner: FormId,
    /// See [`Crime::witnesses`].
    pub witnesses: Vec<FormId>,
    /// See [`Crime::fine`].
    pub fine: u32,
    /// See [`Crime::faction`].
    pub faction: FormId,
    /// See [`Crime::is_known_for_good`].
    pub is_known_for_good: bool,
    /// See [`Crime::comments`].
    pub comments: u16,
    /// See [`Crime::is_settled`].
    pub is_settled: bool,
    /// See [`Crime::day`].
    pub day: u32,
}

/// A date in one number: nine bits for the day, four for the month, and the rest for the year.
pub fn packed(date: Date) -> u32 {
    (date.year << 4 | date.month) << 9 | date.day
}

fn yes(reader: &mut Reader<'_>) -> Result<bool> {
    Ok(reader.read::<u8>()? != 0)
}

impl SavedCrime {
    /// Reads one. Old saves do not say on which day it was: then it is `today`, counted from the start of the game.
    ///
    /// # Errors
    ///
    /// If the data ends before the crime does, or names a form that the save does not have.
    pub fn read(reader: &mut Reader<'_>, today: u32) -> Result<Self> {
        Ok(Self {
            users: reader.read()?,
            kind: reader.read()?,
            is_reported: yes(reader)?,
            loot_count: reader.read()?,
            number: reader.read()?,
            guards_respond: yes(reader)?,
            date: reader.read()?,
            time: reader.read()?,
            target: reader.form()?,
            criminal: reader.form()?,
            loot: reader.form()?,
            owner: reader.form()?,
            witnesses: {
                let count = reader.count()?;
                (0..count).map(|_| reader.form()).collect::<Result<_>>()?
            },
            fine: reader.read()?,
            faction: reader.form()?,
            is_known_for_good: yes(reader)?,
            comments: reader.read()?,
            is_settled: reader.version() >= SAYS_SETTLED && yes(reader)?,
            day: if reader.version() >= HAS_DAY { reader.read()? } else { today },
        })
    }

    /// Writes it as the newest version does.
    pub fn write(&self, writer: &mut Writer<'_>) {
        writer.bytes(self.users.to_le_bytes());
        writer.bytes(self.kind.to_le_bytes());
        writer.bytes([self.is_reported.into()]);
        writer.bytes(self.loot_count.to_le_bytes());
        writer.bytes(self.number.to_le_bytes());
        writer.bytes([self.guards_respond.into()]);
        writer.bytes(self.date.to_le_bytes());
        writer.bytes(self.time.to_le_bytes());
        [self.target, self.criminal, self.loot, self.owner].into_iter().for_each(|form| writer.form(form));
        // A count beyond 32 bits would need more witnesses than there are forms.
        writer.count(self.witnesses.len() as u32);
        self.witnesses.iter().for_each(|&witness| writer.form(witness));
        writer.bytes(self.fine.to_le_bytes());
        writer.form(self.faction);
        writer.bytes([self.is_known_for_good.into()]);
        writer.bytes(self.comments.to_le_bytes());
        writer.bytes([self.is_settled.into()]);
        writer.bytes(self.day.to_le_bytes());
    }
}

impl SavedCrimes {
    /// Reads the whole part. `today` is as in [`SavedCrime::read`].
    ///
    /// # Errors
    ///
    /// If the data ends too early, or names a form that the save does not have.
    pub fn read(reader: &mut Reader<'_>, today: u32) -> Result<Self> {
        let mut saved = Self {
            action_comment: reader.read()?,
            knock_comment: reader.read()?,
            update: reader.read()?,
            next_number: reader.read()?,
            lists: Default::default(),
        };
        for list in &mut saved.lists {
            let count = reader.count()?;
            *list = (0..count).map(|_| SavedCrime::read(reader, today)).collect::<Result<_>>()?;
        }
        Ok(saved)
    }

    /// Writes the whole part.
    pub fn write(&self, writer: &mut Writer<'_>) {
        for timer in [self.action_comment, self.knock_comment, self.update] {
            writer.bytes(timer.to_le_bytes());
        }
        writer.bytes(self.next_number.to_le_bytes());
        for list in &self.lists {
            writer.count(list.len() as u32);
            list.iter().for_each(|crime| crime.write(writer));
        }
    }
}

/// Finds the numbers of references and the other way round, as saves name everything by its number.
pub trait Names {
    /// The number of a reference, if it is still there.
    fn id(&self, reference: ReferenceKey) -> Option<FormId>;
    /// The reference with a number, if it is there.
    fn reference(&self, id: FormId) -> Option<ReferenceKey>;
    /// The actor with a number, if they are there.
    fn actor(&self, id: FormId) -> Option<ActorKey>;
    /// The date of a day, counted from the start of the game.
    fn date(&self, day: u32) -> Date;
}

/// A reference that is gone has no number.
const NO_FORM: FormId = FormId(0);

fn link<T>(id: FormId) -> Option<Link<T>> {
    (id != NO_FORM).then(|| Link::new(id))
}

impl Crime {
    /// What a save has of it. `alarms` says how many alarms there are because of it.
    pub fn save(&self, alarms: u32, now: Now, names: &impl Names) -> SavedCrime {
        let id = |reference: Option<ReferenceKey>| reference.and_then(|it| names.id(it)).unwrap_or(NO_FORM);
        SavedCrime {
            users: alarms + self.witnesses.len() as u32,
            kind: self.kind as u32,
            is_reported: self.is_reported,
            loot_count: self.loot.map_or(1, |(_, count)| count),
            number: self.number,
            guards_respond: self.guards_respond,
            date: packed(names.date(self.day)),
            time: self.time - now.seconds,
            target: id(self.target),
            criminal: id(self.criminal.map(Into::into)),
            loot: self.loot.map_or(NO_FORM, |(loot, _)| loot.id),
            owner: match self.owner {
                None => NO_FORM,
                Some(Who::Base(base)) => base.id,
                Some(Who::Actor(actor)) => actor,
            },
            witnesses: self.witnesses.iter().map(|&witness| id(Some(witness.into()))).collect(),
            fine: self.fine,
            faction: self.faction.map_or(NO_FORM, |faction| faction.id),
            is_known_for_good: self.is_known_for_good,
            comments: self.comments,
            is_settled: self.is_settled,
            day: self.day,
        }
    }

    /// The crime that a save has. Nothing if there is no such kind.
    ///
    /// Witnesses who are not there any more are left out. Nobody knows what the loot was worth: as in the original, it counts as 1 cap.
    pub fn load(saved: &SavedCrime, now: Now, names: &impl Names) -> Option<Self> {
        let kind = *CrimeKind::ALL.get(saved.kind as usize)?;
        let owner = link(saved.owner).map(|base| names.actor(base.id).map_or(Who::Base(base), |_| Who::Actor(base.id)));
        Some(Self {
            kind,
            number: saved.number,
            criminal: names.actor(saved.criminal),
            target: names.reference(saved.target),
            loot: link(saved.loot).map(|loot| (loot, saved.loot_count)),
            owner,
            value: 1,
            weight: 0.0,
            witnesses: saved.witnesses.iter().filter_map(|&witness| names.actor(witness)).collect(),
            faction: link(saved.faction),
            fine: saved.fine,
            time: now.seconds + saved.time,
            day: saved.day,
            is_settled: saved.is_settled,
            is_reported: saved.is_reported,
            guards_respond: saved.guards_respond,
            is_known_for_good: saved.is_known_for_good,
            is_taken_over: false,
            comments: saved.comments,
        })
    }
}

impl Crimes {
    /// The lists of crimes for a save. `alarms` says how many alarms there are because of a crime with this number.
    pub fn save(&self, now: Now, alarms: impl Fn(u32) -> u32, names: &impl Names) -> [Vec<SavedCrime>; LISTS] {
        let mut lists: [Vec<SavedCrime>; LISTS] = Default::default();
        for (list, kind) in lists.iter_mut().zip(CrimeKind::ALL) {
            list.extend(self.details(kind).map(|(_, crime)| crime.save(alarms(crime.number), now, names)));
        }
        lists
    }

    /// Takes over the crimes of a save, and forgets all others. Each list is the other way round afterwards, as in the
    /// original: the crime that came last is put in front.
    pub fn load(saved: &SavedCrimes, now: Now, names: &impl Names) -> Self {
        let crimes = saved.lists.iter().flatten().filter_map(|crime| Crime::load(crime, now, names));
        Self::restore(crimes, saved.next_number)
    }
}
