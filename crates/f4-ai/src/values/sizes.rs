//! Sizes of a body, kept so that they need not be worked out each time.

use f4_formats::Result;
use f4_save::{Reader, Writer};

/// The box around a body that stands at the origin and looks along y, in game units, and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// The corner with the lowest numbers.
    pub min: [f32; 3],
    /// The corner with the highest numbers.
    pub max: [f32; 3],
    /// What both have to be multiplied by.
    pub scale: f32,
}

impl Body {
    /// Nobody is narrower or shorter than this. It is also the size of somebody whose box is empty.
    const LEAST: f32 = 32.0;

    /// The radius of the circle around the body, as seen from above.
    pub fn radius(&self) -> f32 {
        const LEAST_RADIUS: f32 = Body::LEAST / 2.0;

        let size = self.across(0).max(self.across(1));
        if size > 0.0 { (self.scale * size * 0.5).max(LEAST_RADIUS) } else { LEAST_RADIUS }
    }

    /// From side to side.
    pub fn width(&self) -> f32 {
        self.size(0)
    }

    /// From the back to the front.
    pub fn length(&self) -> f32 {
        self.size(1)
    }

    /// From the middle to the front.
    pub fn length_ahead(&self) -> f32 {
        const OF_EMPTY_BOX: f32 = Body::LEAST / 2.0;

        let (back, front) = (self.min[1], self.max[1]);
        if front - back > 0.0 { front * self.scale } else { OF_EMPTY_BOX }
    }

    fn size(&self, axis: usize) -> f32 {
        let across = self.across(axis);
        if across > 0.0 { (self.scale * across).max(Self::LEAST) } else { Self::LEAST }
    }

    /// Twice the way from the middle to the side that is farther away.
    fn across(&self, axis: usize) -> f32 {
        self.max[axis].max(-self.min[axis]) * 2.0
    }
}

/// What was worked out about an actor. Nothing stands for what has to be worked out again.
///
/// The original has speeds here as well, which are in saves and always 0: nothing sets or reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    /// See [`Body::radius`].
    pub radius: Option<f32>,
    /// See [`Body::width`].
    pub width: Option<f32>,
    /// See [`Body::length`].
    pub length: Option<f32>,
    /// See [`Body::length_ahead`].
    pub length_ahead: Option<f32>,
    /// How much harm they do in each second.
    pub damage_per_second: Option<f32>,
    /// How high the eyes are above the ground.
    pub eye_level: Option<f32>,
    /// Whether they count as a person and not as a creature.
    pub is_person: Option<bool>,
    /// Whether they count as undead.
    pub is_undead: Option<bool>,
    /// Whether they, or whom they follow, belong to a faction that fights.
    pub is_combatant: Option<bool>,
    /// Bits of the original that are about other things, such as whether somebody is a ghost. What most of them mean
    /// is not known here.
    pub other_flags: u32,
}

/// The bits that say which sizes are known.
mod known {
    pub(super) const RADIUS: u32 = 1;
    pub(super) const WIDTH: u32 = 1 << 1;
    pub(super) const LENGTH: u32 = 1 << 2;
    pub(super) const DAMAGE_PER_SECOND: u32 = 1 << 3;
    pub(super) const EYE_LEVEL: u32 = 1 << 9;
    pub(super) const LENGTH_AHEAD: u32 = 1 << 15;
    /// The first of four bits for [`Values::is_damaged`](super::super::Values::is_damaged).
    pub(super) const FIRST_DAMAGED: u32 = 21;
    pub(super) const IS_PERSON: u32 = 1 << 25;
    pub(super) const IS_UNDEAD: u32 = 1 << 26;
    pub(super) const IS_COMBATANT: u32 = 1 << 27;
    /// All of them.
    pub(super) const ALL: u32 = RADIUS
        | WIDTH
        | LENGTH
        | DAMAGE_PER_SECOND
        | EYE_LEVEL
        | LENGTH_AHEAD
        | 0xf << FIRST_DAMAGED
        | IS_PERSON
        | IS_UNDEAD
        | IS_COMBATANT;
}

/// The bits for the answers to questions, apart from whether they are known.
mod answer {
    pub(super) const IS_COMBATANT: u32 = 1;
    pub(super) const IS_PERSON: u32 = 1 << 1;
    pub(super) const IS_UNDEAD: u32 = 1 << 2;
}

impl Sizes {
    /// What stands for a size that is not known.
    const UNKNOWN: f32 = -1.0;
    /// How many speeds a save has after the sizes.
    const SPEEDS: usize = 4;
    /// How many lists of values a save has after that: as they were, and without effects and damage.
    const LISTS: usize = 2;

    /// Forgets what depends on the model, as when somebody gets another one.
    pub fn forget_model(&mut self) {
        self.radius = None;
        self.width = None;
        self.length = None;
        self.length_ahead = None;
        self.eye_level = None;
    }

    /// Writes them as the original does, together with [`Values::is_damaged`](super::Values::is_damaged), which it
    /// keeps in the same place. The values that the original remembers there are left out, as if it had none: it works
    /// them out again.
    pub fn save(&self, is_damaged: [bool; 4], writer: &mut Writer<'_>) {
        let bit = |is_set: bool, bit: u32| if is_set { bit } else { 0 };
        let damaged = (known::FIRST_DAMAGED..).zip(is_damaged).map(|(place, is_damaged)| bit(is_damaged, 1 << place));
        let flags = [
            self.other_flags & !known::ALL,
            bit(self.radius.is_some(), known::RADIUS),
            bit(self.width.is_some(), known::WIDTH),
            bit(self.length.is_some(), known::LENGTH),
            bit(self.damage_per_second.is_some(), known::DAMAGE_PER_SECOND),
            bit(self.eye_level.is_some(), known::EYE_LEVEL),
            bit(self.length_ahead.is_some(), known::LENGTH_AHEAD),
            bit(self.is_person.is_some(), known::IS_PERSON),
            bit(self.is_undead.is_some(), known::IS_UNDEAD),
            bit(self.is_combatant.is_some(), known::IS_COMBATANT),
        ];
        let flags = flags.into_iter().chain(damaged).fold(0, |all, flag| all | flag);
        let answers = bit(self.is_combatant == Some(true), answer::IS_COMBATANT)
            | bit(self.is_person == Some(true), answer::IS_PERSON)
            | bit(self.is_undead == Some(true), answer::IS_UNDEAD);
        writer.bytes(flags.to_le_bytes());
        writer.bytes(answers.to_le_bytes());

        let Self { radius, width, length, length_ahead, damage_per_second, eye_level, .. } = *self;
        for size in [radius, width, length, length_ahead, damage_per_second, eye_level] {
            writer.bytes(size.unwrap_or(Self::UNKNOWN).to_le_bytes());
        }
        writer.bytes([0; Self::SPEEDS * size_of::<f32>()]);
        writer.bytes([0; Self::LISTS * size_of::<u32>()]);
    }

    /// Reads what [`save`](Self::save) or the original wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(reader: &mut Reader<'_>) -> Result<(Self, [bool; 4])> {
        let [flags, answers]: [u32; 2] = reader.read()?;
        let [radius, width, length, length_ahead, damage_per_second, eye_level]: [f32; 6] = reader.read()?;
        let _speeds: [f32; Self::SPEEDS] = reader.read()?;
        for _ in 0..Self::LISTS {
            let count: u32 = reader.read()?;
            for _ in 0..count {
                reader.form()?;
                let _value: f32 = reader.read()?;
                let _is_outdated: u8 = reader.read()?;
            }
        }

        let size = |bit: u32, size: f32| (flags & bit != 0).then_some(size);
        let question = |bit: u32, answer: u32| (flags & bit != 0).then_some(answers & answer != 0);
        let sizes = Self {
            radius: size(known::RADIUS, radius),
            width: size(known::WIDTH, width),
            length: size(known::LENGTH, length),
            length_ahead: size(known::LENGTH_AHEAD, length_ahead),
            damage_per_second: size(known::DAMAGE_PER_SECOND, damage_per_second),
            eye_level: size(known::EYE_LEVEL, eye_level),
            is_person: question(known::IS_PERSON, answer::IS_PERSON),
            is_undead: question(known::IS_UNDEAD, answer::IS_UNDEAD),
            is_combatant: question(known::IS_COMBATANT, answer::IS_COMBATANT),
            other_flags: flags & !known::ALL,
        };
        Ok((sizes, std::array::from_fn(|place| flags >> (known::FIRST_DAMAGED as usize + place) & 1 != 0)))
    }
}
