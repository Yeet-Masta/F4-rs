//! What the HUD says about what one looks at.

use f4_platform::input::controls::Context;
use f4_world::{CommandKind, ReferenceKey};

use super::{
    super::crosshair::Aim,
    filled,
    sight::{Condition, Kind, Person, Sight, Target, Way, Weapon},
};
use crate::menus::prompt::choices::{self, Choice};

/// What the HUD says about what one looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    /// The name, or nothing.
    pub name: String,
    /// What the button does. If that is empty, there is no button.
    pub button: String,
    /// What the second button does. If that is empty, there is none, but for holotapes.
    pub second_button: String,
    /// Whether the button works now.
    pub is_enabled: bool,
    /// Whether the second button works now.
    pub is_second_enabled: bool,
    /// Whether it is a tape, which the second button plays.
    pub is_holotape: bool,
    /// Whether it has a legendary part.
    pub is_legendary: bool,
    /// Whether the player looks for it.
    pub is_tagged: bool,
}

/// What the HUD says while there is a [`Prompt`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// What one reads.
    pub prompt: Prompt,
    /// What it is about. A door that one passes without using it is not meant here.
    pub target: Option<ReferenceKey>,
    /// Whether using it is a crime.
    pub is_crime: bool,
    /// What the keys do meanwhile, if it is not the usual.
    pub context: Option<Context>,
}

/// The name of a thing, and what is on the lines below it.
///
/// As in the original, something without a name has its next line in that place.
fn split_name(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches('\n');
    text.split_once('\n').unwrap_or((text, ""))
}

impl Person {
    /// Whether one can use somebody at all, as far as it depends on them.
    fn is_usable(&self) -> bool {
        let is_up = matches!(self.condition, Condition::Alive | Condition::Restrained);
        let talks_while_down = self.condition == Condition::Down && self.talks_when_down;
        self.is_mount || !self.is_inactive && self.has_mind && is_up || talks_while_down
    }
}

/// What the name and the buttons are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
    /// What perks and others let one do.
    Choices,
    /// What a companion would do.
    Command,
    /// What the key for using things does.
    Use,
    /// A door that one passes without using it.
    Door,
}

impl<'a, S> Sight<'a, S> {
    /// What the HUD says, if it says anything.
    pub fn shown(&self) -> Option<Shown> {
        self.is_shown().then(|| {
            let prompt = self.prompt();
            Shown {
                is_crime: self.is_crime(&prompt.button),
                prompt,
                target: self.found.target(),
                context: self.context(),
            }
        })
    }

    fn is_shown(&self) -> bool {
        let is_blocked = self.player.is_in_pipboy
            || self.is_suppressed
            || self.shows_contents
            || self.is_companion_menu_open
            || self.found.is(Way::Speech);
        !is_blocked
            && match self.subject() {
                Some(Subject::Choices | Subject::Use | Subject::Door) => true,
                // A door is a reason too, although one then reads what the companion would do.
                Some(Subject::Command) => self.can_command_now() || self.door.is_some(),
                None => false,
            }
    }

    fn subject(&self) -> Option<Subject> {
        if self.has_choices() {
            Some(Subject::Choices)
        } else if self.is_commanding() {
            Some(Subject::Command)
        } else if self.can_be_used() {
            Some(Subject::Use)
        } else {
            self.door.map(|_| Subject::Door)
        }
    }

    fn person(&self) -> Option<&Person> {
        self.target.as_ref()?.person.as_ref()
    }

    /// Whether there is somebody who listens to what the player says.
    fn has_listener(&self) -> bool {
        self.player.commanded.as_ref().is_some_and(|somebody| !somebody.is_down || somebody.talks_when_down)
    }

    /// Whether the player looks at the one whom they tell what to do.
    fn sees_commanded(&self) -> bool {
        self.person().is_some_and(|person| person.is_commanded)
    }

    fn sees_commanded_robot(&self) -> bool {
        self.person().is_some_and(|person| person.is_commanded && person.is_commanded_robot)
    }

    /// Whether other buttons take the place of the usual one.
    fn has_choices(&self) -> bool {
        let is_near = self.target.as_ref().is_some_and(|target| target.is_near);
        let is_for_companion = self.has_listener() && self.sees_commanded() && is_near;
        self.buttons.is_some() && !self.player.is_carrying && !is_for_companion
    }

    /// Whether the key tells somebody what to do.
    fn is_commanding(&self) -> bool {
        self.person().is_some_and(|person| person.does_favors)
            || if self.found.is_for_player {
                self.person().is_some_and(|person| person.needs_help) || self.sees_commanded_robot()
            } else {
                self.has_listener()
            }
    }

    /// Whether the player can say something now.
    fn can_command_now(&self) -> bool {
        let begins_to_talk = self.person().is_some_and(|person| person.begins_to_talk);
        self.player.command.is_some() && !begins_to_talk && !self.player.is_talking
    }

    /// Whether the key for using things does so with what the player looks at.
    fn can_be_used(&self) -> bool {
        let Some(target) = &self.target else { return false };
        let player = &self.player;
        let is_own_robot = player.robot.is_some() && player.robot == self.found.target();
        let is_player_busy = player.is_carrying || is_own_robot || player.is_aiming || player.is_riding;
        let is_enemy = target.person.is_some_and(|person| person.is_enemy);
        let cannot_drink = player.wears_power_armor && target.kind == Kind::Water;
        let is_usable = target.person.is_none_or(|person| person.is_usable()) || target.is_usable_from_afar;
        !is_player_busy
            && !is_enemy
            && !cannot_drink
            && player.may_use
            && is_usable
            && !target.is_forbidden
            && (!target.is_destroyed || target.person.is_some())
            && !target.is_silent
            && !target.text.is_empty()
    }

    /// The name of what one uses, and below it what that does.
    fn text_of_use<'t>(&'t self, target: &'t Target<'a>) -> &'t str {
        let has_only_name = self.found.is(Way::Telekinesis) && self.player.has_telekinesis;
        if target.kind == Kind::Water && !self.has_listener() {
            &self.words.drink
        } else if has_only_name {
            &target.name
        } else {
            filled(&target.perk_text).unwrap_or(&target.text)
        }
    }

    fn prompt(&self) -> Prompt {
        let subject = self.subject();
        let target = self.target.as_ref();
        let names_companion = subject == Some(Subject::Command)
            && self.player.command != Some(CommandKind::Heal)
            && self.player.commanded.is_some();
        let (name, button) = match subject {
            Some(Subject::Choices) => self.text_of_choice(),
            Some(Subject::Command) => (self.name_for_command(), self.text_of_command()),
            Some(Subject::Use) => {
                let (name, button) = target.map_or(("", ""), |target| split_name(self.text_of_use(target)));
                (name.to_owned(), button.to_owned())
            }
            Some(Subject::Door) | None => (self.door.unwrap_or_default().to_owned(), String::new()),
        };
        let second = self.second_choice();
        Prompt {
            name,
            button,
            second_button: second.map_or_else(String::new, |second| second.text.to_string()),
            is_enabled: self.player.may_press,
            is_second_enabled: self.player.may_press && second.is_some_and(|second| second.is_enabled),
            is_holotape: target.is_some_and(|target| target.kind == Kind::Holotape) && !self.is_commanding(),
            is_legendary: target.is_some_and(|target| target.is_legendary) && !names_companion,
            is_tagged: target.is_some_and(|target| target.is_tagged),
        }
    }

    fn text_of_choice(&self) -> (String, String) {
        let text = self.choices.first().map_or("", |choice| &*choice.text);
        if text.contains('\n') {
            let (name, button) = split_name(text);
            return (name.to_owned(), button.to_owned());
        }
        let name = self.target.as_ref().map_or("", |target| &target.name);
        (name.to_owned(), text.to_owned())
    }

    fn second_choice(&self) -> Option<&Choice<S>> {
        self.choices.get(1).filter(|_| self.has_choices() && self.buttons == Some(choices::Rollover::Two))
    }

    /// Whose name stands over the button: the companion's, or if there is none, that of what one looks at.
    fn name_for_command(&self) -> String {
        if self.player.command == Some(CommandKind::Heal) {
            return String::new();
        }
        let commanded = self.player.commanded.as_ref().map(|somebody| &somebody.name);
        commanded.or(self.target.as_ref().map(|target| &target.name)).map_or_else(String::new, ToString::to_string)
    }

    /// What the companion would do, and with what.
    fn text_of_command(&self) -> String {
        let Some(command) = self.player.command else { return String::new() };
        let errand = self.target.as_ref().map(|target| &target.errand);
        let Some(text) = self.words.of_command(command, errand) else { return String::new() };
        let has_no_object = self.sees_commanded() || matches!(command, CommandKind::Call | CommandKind::Move);
        match &self.target {
            Some(target) if !has_no_object => format!("{text} {}", target.name),
            _ => text.to_string(),
        }
    }

    fn is_crime(&self, button: &str) -> bool {
        // The word decides, and not what one does.
        let says = |word: &str| button.eq_ignore_ascii_case(word);
        says(&self.words.pickpocket)
            || self.target.as_ref().is_some_and(|target| {
                let is_disarmed = target.kind == Kind::Projectile && says(&self.words.disarm);
                !is_disarmed && target.errand.is_crime
            })
    }

    fn context(&self) -> Option<Context> {
        Some(match self.buttons.filter(|_| self.has_choices())? {
            choices::Rollover::One => Context::SpecialActivate,
            choices::Rollover::Two => Context::SecondActivate,
        })
    }

    /// What the crosshair is for.
    pub fn aim(&self) -> Aim {
        if self.shows_contents {
            return Aim::Activate;
        }
        if self.is_shown() {
            let is_for_companion = !self.found.is_for_player || self.sees_commanded_robot();
            let commands = self.is_commanding() && self.has_listener() && is_for_companion;
            return if commands { Aim::Command } else { Aim::Activate };
        }
        match self.player.weapon {
            Weapon::Holstered => Aim::Holstered,
            Weapon::Fists => Aim::Fists,
            Weapon::Melee => Aim::Melee,
            Weapon::Gun { .. } if !self.player.is_aiming => Aim::Gun,
            Weapon::Gun { has_scope: true } => Aim::Scope,
            Weapon::Gun { has_scope: false } => Aim::Sights,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            command::{Errand, Words},
            sight::{Found, Player},
        },
        *,
    };
    use crate::menus::prompt::choices::Slot;

    /// What the HUD says about something that is there to be used, after a change.
    fn shown(change: impl FnOnce(&mut Sight<'_, ()>)) -> Option<Shown> {
        let words = Words::default();
        let errand = Errand { is_crime: true, ..Errand::default() };
        let target = Target { name: "Mug".into(), text: "Mug\nSteal".into(), errand, ..Target::default() };
        let mut sight = Sight {
            found: Found { hand: Some(ReferenceKey::default()), is_for_player: true, ..Found::default() },
            target: Some(target),
            player: Player { may_press: true, may_use: true, ..Player::default() },
            buttons: None,
            choices: &[],
            door: None,
            is_companion_menu_open: false,
            is_suppressed: false,
            shows_contents: false,
            words: &words,
        };
        change(&mut sight);
        sight.shown()
    }

    #[test]
    fn the_button_has_the_line_below_the_name() {
        assert_eq!(split_name("Mug\nSteal"), ("Mug", "Steal"));
        assert_eq!(split_name("Safe\nUnlock\n[Novice]"), ("Safe", "Unlock\n[Novice]"));
        assert_eq!(split_name("\nSteal"), ("Steal", ""));
        assert_eq!(split_name("Mug"), ("Mug", ""));
    }

    #[test]
    fn what_belongs_to_others_is_stolen() {
        let Shown { prompt, is_crime, context, .. } = shown(|_| {}).expect("one can take it");
        assert_eq!((&*prompt.name, &*prompt.button, prompt.is_enabled), ("Mug", "Steal", true));
        assert!(is_crime);
        assert_eq!(context, None);
    }

    #[test]
    fn hands_have_to_be_free() {
        assert_eq!(shown(|sight| sight.player.is_carrying = true), None);
        assert_eq!(shown(|sight| sight.player.is_aiming = true), None);
        assert_eq!(shown(|sight| sight.shows_contents = true), None);
    }

    #[test]
    fn choices_take_the_place_of_the_button() {
        let choices = [(Slot::A, "Talk"), (Slot::X, "Trade")].map(|(slot, text)| Choice {
            slot,
            text: text.into(),
            is_enabled: true,
            source: (),
        });
        let words = Words::default();
        let sight = Sight {
            found: Found::default(),
            target: Some(Target { name: "Piper".into(), ..Target::default() }),
            player: Player::default(),
            buttons: Some(choices::Rollover::Two),
            choices: &choices,
            door: None,
            is_companion_menu_open: false,
            is_suppressed: false,
            shows_contents: false,
            words: &words,
        };
        let Shown { prompt, context, .. } = sight.shown().expect("there are choices");
        assert_eq!(context, Some(Context::SecondActivate));
        assert_eq!([prompt.name, prompt.button, prompt.second_button], ["Piper", "Talk", "Trade"]);
    }
}
