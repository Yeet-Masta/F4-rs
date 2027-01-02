//! What an editor fills in for a new condition, so that most only need a parameter.

use super::{Comparison, Condition, Parameter, ParametersAre, Subject, Value};

/// How a new condition compares the answer of its function.
struct Suggestion {
    comparison: Comparison,
    value: f32,
    /// The first parameter.
    parameter: u32,
}

impl Suggestion {
    /// What is suggested for a function with this number. Nothing for most of them.
    fn new(function: u16) -> Option<Self> {
        /// The number of weapons among the types of forms.
        const WEAPONS: u32 = 43;
        /// What the original fills in for ways into furniture. Which one that is, is not known.
        const FIRST_ENTRY: u32 = 1;

        let holds = Self { comparison: Comparison::Equal, value: 1.0, parameter: 0 };
        Some(match function {
            // Whether something is closer than 100 units: `GetDistance`.
            1 => Self { comparison: Comparison::Less, value: 100.0, parameter: 0 },
            // `GetStage`, `GetStageDone`, `IsRaining`, `GetIsCreature`, `GetInCell`, `GetIsClass`, `GetIsRace`,
            // `GetIsSex`, `GetInFaction`, `GetIsID`, `GetIsAlerted`.
            58 | 59 | 62 | 64 | 67..=72 | 91 => holds,
            // `IsTorchOut`, `IsShieldOut`, `IsFacingUp`, `IsWaiting`, `IsIdlePlaying`.
            102 | 103 | 106 | 111 | 112 => holds,
            // `GetKnockedState`.
            107 => Self { comparison: Comparison::NotEqual, value: 0.0, parameter: 0 },
            // `GetIsUsedItemType`.
            247 => Self { parameter: WEAPONS, ..holds },
            // `IsScenePlaying`, `IsWeaponOut`, `GetInWorldspace`, `IsSceneActionComplete`.
            248 | 263 | 310 | 550 => holds,
            // `IsFurnitureEntryType`, `IsFurnitureExitType`.
            439 | 637 => Self { parameter: FIRST_ENTRY, ..holds },
            _ => return None,
        })
    }
}

impl Default for Condition {
    /// A new condition asks whether something is a certain object.
    fn default() -> Self {
        /// The number of `GetIsID`.
        const IS_OBJECT: u16 = 72;
        let mut condition = Self {
            comparison: Comparison::Equal,
            value: Value::Number(0.0),
            or_next: false,
            function: 0,
            parameters: [Parameter::default(), Parameter::default()],
            parameters_are: ParametersAre::Themselves,
            subject: Subject::Itself,
            reference: None,
            subject_data: u32::MAX,
            link_keyword: None,
            has_flag_16: false,
            has_old_actor_values: false,
        };
        condition.ask(IS_OBJECT);
        condition
    }
}

impl Condition {
    /// Lets it ask another function, and forgets the parameters of the one before. For some functions the original
    /// suggests how the answer is compared. Otherwise that stays as it was, and so does a global variable.
    ///
    /// Scripts of the console count functions from 4096, and that number is fine too. Nothing happens for a number that no
    /// function has.
    pub fn ask(&mut self, function: u16) {
        /// The first number in scripts of the console, and the highest one here.
        const IN_SCRIPTS: u16 = 0x1000;
        const LAST: u16 = 0x331;

        let function = function.checked_sub(IN_SCRIPTS).unwrap_or(function);
        if function > LAST {
            return;
        }
        self.function = function;
        self.parameters = [Parameter::default(), Parameter::default()];
        if let Some(Suggestion { comparison, value, parameter }) = Suggestion::new(function) {
            self.comparison = comparison;
            self.parameters[0].number = parameter;
            if let Value::Number(number) = &mut self.value {
                *number = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_condition_is_about_an_object() {
        let condition = Condition::default();
        assert_eq!((condition.function, condition.comparison), (72, Comparison::Equal));
        assert_eq!(condition.value, Value::Number(1.0));
    }

    #[test]
    fn a_global_variable_stays() {
        let mut condition = Condition { value: Value::Global(None), ..Condition::default() };
        condition.ask(0x1001);
        assert_eq!((condition.function, condition.comparison), (1, Comparison::Less));
        assert_eq!(condition.value, Value::Global(None));
        condition.ask(0x332);
        assert_eq!(condition.function, 1);
    }
}
