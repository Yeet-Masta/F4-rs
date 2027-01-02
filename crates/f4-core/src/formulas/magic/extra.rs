//! What souls are worth.

use super::Soul;
use crate::settings::settings;

settings! {
    /// How much charge each kind of [`Soul`] gives to an enchanted thing.
    pub struct SoulValues {
        /// For [`Soul::Petty`].
        petty: i32 = Game("iSoulLevelValuePetty", 250),
        /// For [`Soul::Lesser`].
        lesser: i32 = Game("iSoulLevelValueLesser", 500),
        /// For [`Soul::Common`].
        common: i32 = Game("iSoulLevelValueCommon", 1000),
        /// For [`Soul::Greater`].
        greater: i32 = Game("iSoulLevelValueGreater", 2000),
        /// For [`Soul::Grand`].
        grand: i32 = Game("iSoulLevelValueGrand", 3000),
    }
}

impl SoulValues {
    /// What a soul is worth. One that somebody took already is worth nothing.
    pub fn worth(&self, soul: Option<Soul>) -> i32 {
        match soul {
            Some(Soul::Petty) => self.petty,
            Some(Soul::Lesser) => self.lesser,
            Some(Soul::Common) => self.common,
            Some(Soul::Greater) => self.greater,
            Some(Soul::Grand) => self.grand,
            None => 0,
        }
    }
}
