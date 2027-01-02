//! What people say in a fight, and how long they are quiet after that.
//!
//! Each [`Line`] has a timer on a [`Board`]: that of the speaker, that of their group, or both. Lines about who was
//! found or lost also have one for everybody in the world. Which words are said is up to
//! quests: the caller looks for them, and speaks them.

use f4_core::{random::Random, settings::settings};
use f4_world::time::{Clock, Timer};

use crate::combat::board::{Board, Key, keys};

settings! {
    /// How long people are quiet in a fight, in seconds, and how far their voices carry, as a part of the usual
    /// distance.
    pub struct LineSettings {
        /// Least time after a line about an attack.
        attack_min: f32 = Game("fCombatDialogueAttackMinElapsedTime", 1.0),
        /// Most time after a line about an attack.
        attack_max: f32 = Game("fCombatDialogueAttackMaxElapsedTime", 5.0),
        /// Distance for attacks and grenades.
        attack_distance: f32 = Game("fCombatDialogueAttackDistanceMult", 0.33),
        /// Distance for strong attacks.
        power_attack_distance: f32 = Game("fCombatDialoguePowerAttackDistanceMult", 0.5),
        /// Distance for blows with a gun or shield.
        bash_distance: f32 = Game("fCombatDialogueBashDistanceMult", 0.33),
        /// Distance for who blocks.
        block_distance: f32 = Game("fCombatDialogueBlockDistanceMult", 0.33),
        /// Distance for who was hit.
        hit_distance: f32 = Game("fCombatDialogueHitDistanceMult", 0.5),
        /// Distance for who dies.
        death_distance: f32 = Game("fCombatDialogueDeathDistanceMult", 1.0),
        /// Least time after the line of somebody who flees.
        flee_min: f32 = Game("fCombatDialogueFleeMinElapsedTime", 3.0),
        /// Most time after the line of somebody who flees.
        flee_max: f32 = Game("fCombatDialogueFleeMaxElapsedTime", 5.0),
        /// Distance for who flees.
        flee_distance: f32 = Game("fCombatDialogueFleeDistanceMult", 1.0),
        /// Least time after the line of somebody who bleeds out.
        bleedout_min: f32 = Game("fCombatDialogueBleedOutMinElapsedTime", 1.0),
        /// Most time after the line of somebody who bleeds out.
        bleedout_max: f32 = Game("fCombatDialogueBleedOutMaxElapsedTime", 5.0),
        /// Distance for who bleeds out.
        bleedout_distance: f32 = Game("fCombatDialogueBleedoutDistanceMult", 0.75),
        /// Least time after a warning.
        avoid_threat_min: f32 = Game("fCombatDialogueAvoidThreatMinElapsedTime", 3.0),
        /// Most time after a warning.
        avoid_threat_max: f32 = Game("fCombatDialogueAvoidThreatMaxElapsedTime", 5.0),
        /// Distance for warnings.
        avoid_threat_distance: f32 = Game("fCombatDialogueAvoidThreatDistanceMult", 1.0),
        /// Least time after a taunt.
        taunt_min: f32 = Game("fCombatDialogueTauntMinElapsedTime", 3.0),
        /// Most time after a taunt.
        taunt_max: f32 = Game("fCombatDialogueTauntMaxElapsedTime", 10.0),
        /// Distance for taunts.
        taunt_distance: f32 = Game("fCombatDialogueTauntDistanceMult", 0.75),
        /// Least time until somebody who could not taunt tries again.
        taunt_retry_min: f32 = Game("fCombatDialogueTauntMinRetryTime", 0.25),
        /// Most time until somebody who could not taunt tries again.
        taunt_retry_max: f32 = Game("fCombatDialogueTauntMaxRetryTime", 1.0),
        /// Least time after a line about a friend who died.
        ally_killed_min: f32 = Game("fCombatDialogueAllyKilledMinElapsedTime", 3.0),
        /// Most time after a line about a friend who died.
        ally_killed_max: f32 = Game("fCombatDialogueAllyKilledMaxElapsedTime", 5.0),
        /// Distance for lines about a friend who died.
        ally_killed_distance: f32 = Game("fCombatDialogueAllyKilledDistanceMult", 0.75),
        /// Least time after orders and calls for help.
        standard_min: f32 = Game("fCombatDialogueStandardMinElapsedTime", 3.0),
        /// Most time after orders and calls for help.
        standard_max: f32 = Game("fCombatDialogueStandardMaxElapsedTime", 5.0),
        /// Distance for all other lines.
        standard_distance: f32 = Game("fCombatDialogueStandardDistanceMult", 1.0),
        /// Least time after a line of somebody who searches.
        searching_min: f32 = Game("fCombatDetectionDialogueIdleMinElapsedTime", 3.0),
        /// Most time after a line of somebody who searches.
        searching_max: f32 = Game("fCombatDetectionDialogueIdleMaxElapsedTime", 10.0),
        /// Least time after a line about a target that was found or lost.
        detection_min: f32 = Game("fCombatDetectionDialogueMinElapsedTime", 1.0),
        /// Most time after a line about a target that was found or lost.
        detection_max: f32 = Game("fCombatDetectionDialogueMaxElapsedTime", 3.0),
        /// Time after such a line in which nobody in the world says another.
        detection_global: f32 = Game("fCombatDetectionDialogueGlobalElapsedTime", 1.0),
        /// Time after the last line before somebody who searches says something while they shoot.
        lost_attack: f32 = Game("fCombatDetectionDialogueLostAttackMinElapsedTime", 5.0),
    }
}

/// Who is quiet after a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quiet {
    Nobody,
    Speaker,
    Group,
    Both,
}

/// What there is to know about a [`Line`].
struct Manner {
    /// What keeps the time, if anything does.
    timer: Option<Key<Timer>>,
    /// The shortest and the longest time.
    times: fn(&LineSettings) -> [f32; 2],
    /// How far it can be heard.
    distance: fn(&LineSettings) -> f32,
    /// Who is quiet after it was said.
    after: Quiet,
    /// Who is quiet after it could not be said.
    after_failure: Quiet,
    /// Whether everybody is quiet after it was said.
    is_global: bool,
}

/// Something that people say in a fight. The numbers are those of the kinds of topics in quests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
#[repr(u8)]
pub enum Line {
    Attack = 25,
    PowerAttack = 26,
    Bash = 27,
    Hit = 28,
    Flee = 29,
    Bleedout = 30,
    AvoidThreat = 31,
    Death = 32,
    Block = 33,
    Taunt = 34,
    ThrowGrenade = 35,
    AllyKilled = 36,
    OrderFallback = 37,
    OrderAdvance = 38,
    OrderFlank = 39,
    OrderTakeCover = 40,
    Fallback = 41,
    RequestSupport = 42,
    ProvideSupport = 43,
    CrippleLimb = 44,
    PairedAttack = 45,
    AlertIdle = 63,
    LostIdle = 64,
    NormalToAlert = 65,
    NormalToCombat = 66,
    NormalToLost = 67,
    AlertToNormal = 68,
    AlertToCombat = 69,
    CombatToNormal = 70,
    CombatToLost = 71,
    LostToNormal = 72,
    LostToCombat = 73,
    DetectFriendDeath = 74,
}

/// The boards with the timers of lines.
#[derive(Debug)]
pub struct Boards<'a> {
    /// That of the speaker.
    pub own: &'a mut Board,
    /// That of their group.
    pub group: &'a mut Board,
    /// The one for all fights.
    pub all: &'a mut Board,
}

impl Line {
    /// All of them.
    pub const ALL: [Self; 33] = [
        Self::Attack,
        Self::PowerAttack,
        Self::Bash,
        Self::Hit,
        Self::Flee,
        Self::Bleedout,
        Self::AvoidThreat,
        Self::Death,
        Self::Block,
        Self::Taunt,
        Self::ThrowGrenade,
        Self::AllyKilled,
        Self::OrderFallback,
        Self::OrderAdvance,
        Self::OrderFlank,
        Self::OrderTakeCover,
        Self::Fallback,
        Self::RequestSupport,
        Self::ProvideSupport,
        Self::CrippleLimb,
        Self::PairedAttack,
        Self::AlertIdle,
        Self::LostIdle,
        Self::NormalToAlert,
        Self::NormalToCombat,
        Self::NormalToLost,
        Self::AlertToNormal,
        Self::AlertToCombat,
        Self::CombatToNormal,
        Self::CombatToLost,
        Self::LostToNormal,
        Self::LostToCombat,
        Self::DetectFriendDeath,
    ];

    fn manner(self) -> Manner {
        /// One that only the speaker thinks of, if at all.
        const OWN: Manner = Manner {
            timer: None,
            times: |_| [0.0; 2],
            distance: |settings| settings.standard_distance,
            after: Quiet::Speaker,
            after_failure: Quiet::Nobody,
            is_global: false,
        };
        const ATTACK: Manner = Manner {
            timer: Some(keys::SAY_ATTACK),
            times: |settings| [settings.attack_min, settings.attack_max],
            distance: |settings| settings.attack_distance,
            ..OWN
        };
        const ORDER: Manner = Manner {
            timer: Some(keys::SAY_ORDER),
            times: |settings| [settings.standard_min, settings.standard_max],
            after: Quiet::Group,
            ..OWN
        };
        /// One about a target that was found or lost.
        const DETECTION: Manner = Manner {
            timer: Some(keys::SAY_SEARCH_CHANGES),
            times: |settings| [settings.detection_min, settings.detection_max],
            after: Quiet::Group,
            is_global: true,
            ..OWN
        };

        match self {
            Self::Attack => ATTACK,
            Self::PowerAttack => Manner { distance: |settings| settings.power_attack_distance, ..ATTACK },
            Self::Bash => Manner { distance: |settings| settings.bash_distance, ..ATTACK },
            Self::Block => Manner { distance: |settings| settings.block_distance, ..ATTACK },
            Self::ThrowGrenade => Manner { after: Quiet::Group, ..ATTACK },
            Self::Hit => Manner { distance: |settings| settings.hit_distance, ..OWN },
            Self::Death => Manner { distance: |settings| settings.death_distance, ..OWN },
            Self::CrippleLimb | Self::PairedAttack => OWN,
            Self::Flee => Manner {
                timer: Some(keys::SAY_FLEE),
                times: |settings| [settings.flee_min, settings.flee_max],
                distance: |settings| settings.flee_distance,
                ..OWN
            },
            Self::Bleedout => Manner {
                timer: Some(keys::SAY_BLEEDOUT),
                times: |settings| [settings.bleedout_min, settings.bleedout_max],
                distance: |settings| settings.bleedout_distance,
                ..OWN
            },
            Self::Taunt => Manner {
                timer: Some(keys::SAY_TAUNT),
                times: |settings| [settings.taunt_min, settings.taunt_max],
                distance: |settings| settings.taunt_distance,
                after: Quiet::Both,
                after_failure: Quiet::Speaker,
                ..OWN
            },
            Self::AvoidThreat => Manner {
                timer: Some(keys::SAY_AVOID_THREAT),
                times: |settings| [settings.avoid_threat_min, settings.avoid_threat_max],
                distance: |settings| settings.avoid_threat_distance,
                ..ORDER
            },
            Self::AllyKilled => Manner {
                timer: Some(keys::SAY_ALLY_KILLED),
                times: |settings| [settings.ally_killed_min, settings.ally_killed_max],
                distance: |settings| settings.ally_killed_distance,
                ..ORDER
            },
            Self::OrderFallback | Self::OrderAdvance | Self::OrderFlank | Self::OrderTakeCover => ORDER,
            Self::Fallback | Self::RequestSupport => Manner { timer: Some(keys::SAY_REQUEST_SUPPORT), ..ORDER },
            Self::ProvideSupport => Manner { timer: Some(keys::SAY_PROVIDE_SUPPORT), ..ORDER },
            Self::AlertIdle | Self::LostIdle => Manner {
                timer: Some(keys::SAY_SEARCHING),
                times: |settings| [settings.searching_min, settings.searching_max],
                after_failure: Quiet::Speaker,
                ..DETECTION
            },
            Self::NormalToAlert | Self::NormalToCombat | Self::NormalToLost => {
                Manner { timer: Some(keys::SAY_SEARCH_BEGINS), ..DETECTION }
            }
            Self::AlertToNormal | Self::CombatToNormal | Self::LostToNormal => {
                Manner { timer: Some(keys::SAY_SEARCH_ENDS), ..DETECTION }
            }
            Self::AlertToCombat | Self::CombatToLost | Self::LostToCombat => DETECTION,
            Self::DetectFriendDeath => Manner { timer: None, ..DETECTION },
        }
    }

    /// Whether the speaker and their group have been quiet long enough.
    ///
    /// With `quiet_for`, so many seconds have to have passed since the last time, whatever was planned then.
    pub fn is_due(self, own: &Board, group: &Board, quiet_for: Option<f32>, clock: Clock) -> bool {
        let Manner { timer: Some(key), after, .. } = self.manner() else { return true };
        let is_over = |board: &Board| {
            let timer = board.value(key);
            match quiet_for {
                // A save has the time until the start, which is over.
                Some(seconds) => -timer.saved(clock)[0] >= seconds,
                None => timer.is_over(clock),
            }
        };
        match after {
            Quiet::Nobody => true,
            Quiet::Speaker => is_over(own),
            Quiet::Group => is_over(group),
            Quiet::Both => is_over(own) && is_over(group),
        }
    }

    /// Lets the speaker and their group be quiet for a while, after the line `was_said` or could not be.
    ///
    /// Without `seconds`, chance decides how long.
    pub fn be_quiet(
        self,
        was_said: bool,
        seconds: Option<f32>,
        boards: &mut Boards<'_>,
        settings: &LineSettings,
        random: &mut Random,
        clock: Clock,
    ) {
        let Manner { timer: Some(key), after, after_failure, .. } = self.manner() else { return };
        let (own, group) = match if was_said { after } else { after_failure } {
            Quiet::Nobody => return,
            Quiet::Speaker => (true, false),
            Quiet::Group => (false, true),
            Quiet::Both => (true, true),
        };
        let timer = Timer::start(self.seconds_of_quiet(seconds, settings, random), clock);
        if own {
            boards.own.set(key, timer);
        }
        if group {
            boards.group.set(key, timer);
        }
    }

    /// Does the same for whoever has one board, and no other.
    pub fn keep_quiet(
        self,
        seconds: Option<f32>,
        board: &mut Board,
        settings: &LineSettings,
        random: &mut Random,
        clock: Clock,
    ) {
        if let Some(key) = self.manner().timer {
            board.set(key, Timer::start(self.seconds_of_quiet(seconds, settings, random), clock));
        }
    }

    fn seconds_of_quiet(self, seconds: Option<f32>, settings: &LineSettings, random: &mut Random) -> f32 {
        seconds.unwrap_or_else(|| {
            let [min, max] = (self.manner().times)(settings);
            random.between(min, max)
        })
    }

    /// Whether words for it should be looked for now: nobody has said something like it just now, and the player can
    /// hear it.
    ///
    /// `distance_squared` is from the speaker to who listens, and `audible` is how far voices usually carry.
    pub fn can_be_heard(
        self,
        boards: &Boards<'_>,
        quiet_for: Option<f32>,
        distance_squared: f32,
        audible: f32,
        settings: &LineSettings,
        clock: Clock,
    ) -> bool {
        let distance = audible * (self.manner().distance)(settings);
        self.is_due(boards.own, boards.group, quiet_for, clock)
            && self.is_due_for_all(boards.all, clock)
            && distance_squared <= distance * distance
    }

    /// Whether everybody in the world has been quiet long enough.
    fn is_due_for_all(self, all: &Board, clock: Clock) -> bool {
        match self.manner() {
            Manner { timer: Some(key), is_global: true, .. } => all.value(key).is_over(clock),
            _ => true,
        }
    }

    /// Says it with the words that were found, and keeps the time after that. Gives whether it was said.
    ///
    /// `speak` lets the speaker say the words, and tells whether they do.
    pub fn say<W>(
        self,
        words: Option<W>,
        speak: impl FnOnce(W) -> bool,
        boards: &mut Boards<'_>,
        settings: &LineSettings,
        random: &mut Random,
        clock: Clock,
    ) -> bool {
        let Manner { timer, after, after_failure, is_global, .. } = self.manner();
        // The words may have been looked for with a shorter time. What the group planned counts here in any case.
        let concerns_group = [after, after_failure].iter().any(|quiet| matches!(quiet, Quiet::Group | Quiet::Both));
        let may_speak = (!concerns_group || self.is_due(boards.own, boards.group, None, clock))
            && self.is_due_for_all(boards.all, clock);
        let was_said = may_speak && words.is_some_and(speak);
        self.be_quiet(was_said, None, boards, settings, random, clock);
        if let (true, true, Some(key)) = (was_said, is_global, timer) {
            boards.all.set(key, Timer::start(settings.detection_global, clock));
        }
        was_said
    }

    /// Whether the player only gasps instead of saying it, as they are out of breath. `stamina` is the part that is
    /// left.
    pub fn is_gasp(self, stamina: f32) -> bool {
        matches!(self, Self::Attack | Self::PowerAttack) && stamina <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_world::time::Clock;

    use super::{Boards, Line, LineSettings};
    use crate::combat::board::Board;

    #[test]
    fn a_group_is_quiet_after_an_order() {
        let (mut own, mut other, mut group, mut all) =
            (Board::default(), Board::default(), Board::default(), Board::default());
        let (settings, mut random, mut clock) = (LineSettings::default(), Random::new(3), Clock::default());
        let mut boards = Boards { own: &mut own, group: &mut group, all: &mut all };
        assert!(Line::OrderFlank.say(Some("go!"), |_| true, &mut boards, &settings, &mut random, clock));
        // All orders share a timer, and a refusal does not start one.
        boards.own = &mut other;
        assert!(!Line::OrderAdvance.say(Some("run!"), |_| true, &mut boards, &settings, &mut random, clock));
        clock.advance(5.0);
        assert!(Line::OrderAdvance.say(Some("run!"), |_| true, &mut boards, &settings, &mut random, clock));
    }

    #[test]
    fn who_cannot_taunt_waits_alone() {
        let (mut own, mut group, mut all) = (Board::default(), Board::default(), Board::default());
        let (settings, mut random, mut clock) = (LineSettings::default(), Random::new(3), Clock::default());
        clock.advance(1.0);
        let mut boards = Boards { own: &mut own, group: &mut group, all: &mut all };
        assert!(!Line::Taunt.say(None::<()>, |()| true, &mut boards, &settings, &mut random, clock));
        assert!(!Line::Taunt.is_due(boards.own, boards.group, None, clock));
        assert!(Line::Taunt.is_due(&Board::default(), boards.group, None, clock));
        // Since when somebody has been quiet counts here, and not for how long they planned it.
        assert!(Line::Taunt.is_due(boards.own, boards.group, Some(0.0), clock));
    }
}
