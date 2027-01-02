//! People pursue a criminal or a trespasser for [`Pursue`](super::steps::Step::Pursue).

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::deeds::Deed;
use crate::packages::made::{Alarm, Eviction};

settings! {
    /// How those who pursue a trespasser warn them.
    pub struct Persistence {
        /// How many seconds a trespasser has after a warning.
        after_warning: f32 = Game("fAITrespassWarningTimer", 10.0),
    }
}

/// Somebody who pursues others, with what they do that has an answer.
pub trait Pursuer {
    /// Does something.
    fn act(&mut self, deed: Deed);

    /// Begins to talk to the player, whom they want to arrest. Returns whether they do.
    fn begins_to_talk(&mut self) -> bool;
}

/// Who is pursued.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pursued {
    /// Who it is.
    pub reference: ReferenceKey,
    /// Whether it is a person.
    pub is_person: bool,
    /// Where they are.
    pub position: Vec3,
    /// The square of how far away they are, in game units.
    pub distance_squared: f32,
    /// Whether the alarm is over for them, for example because they gave up.
    pub is_settled: bool,
    /// Whether they are where they may not be.
    pub is_trespassing: bool,
}

/// What somebody does far from the player who pursues somebody, if they know `pursued`. `is_alarmed` says whether they
/// raise an alarm themselves, and `is_seen` whether the game looks at the pursued one closely.
pub fn pursue_far(pursued: Option<&Pursued>, had_target: bool, is_alarmed: bool, is_seen: bool) -> Vec<Deed> {
    /// Who is farther away than that, squared, is followed.
    const FAR: f32 = 40_000.0;

    let mut deeds = if had_target { Vec::new() } else { vec![Deed::FindTarget] };
    let Some(pursued) = pursued else {
        deeds.push(Deed::GoOn(1));
        return deeds;
    };
    if pursued.is_settled {
        deeds.push(Deed::StopAlarm);
        return deeds;
    }
    if is_seen && !is_alarmed {
        deeds.extend([Deed::GoOn(2), Deed::Reassure(pursued.reference)]);
    }
    deeds.push(if pursued.distance_squared > FAR { Deed::Pursue } else { Deed::GoOn(1) });
    deeds
}

/// Why somebody is pursued.
#[derive(Debug, PartialEq)]
pub enum Reason<'a> {
    /// They are where they may not be.
    Trespass {
        /// How often they were warned.
        eviction: &'a mut Eviction,
        /// Whether nobody at all may be in the room.
        is_forbidden_room: bool,
        /// Whether guards respond to the crime already that it became.
        have_guards_responded: bool,
    },
    /// They did something.
    Crime(&'a mut Alarm, Suspect),
    /// Nobody remembers it.
    Unknown,
}

/// What matters for somebody who is pursued for a crime.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Suspect {
    /// Whether it is the player. What follows only counts for the player.
    pub is_player: bool,
    /// Whether they owe nothing for crimes.
    pub is_free_of_debt: bool,
    /// Whether they sleep or wait, and do not travel meanwhile.
    pub is_asleep: bool,
    /// Whether they resist.
    pub resists: bool,
    /// Whether the pursuer sees them, in whatever direction.
    pub is_seen: bool,
    /// Whether the pursuer talks to them already.
    pub is_talked_to: bool,
    /// Whether a menu shows a conversation.
    pub is_menu_open: bool,
    /// With whom they talk, and whether that conversation may be ended.
    pub conversation: Option<(ReferenceKey, bool)>,
    /// Whether the pursuer arrests them as soon as they talk.
    pub is_arrested_at_once: bool,
}

/// Pursues somebody for a frame, if they are near the player. `seconds` is how long the frame took, and `is_upright` says
/// whether the pursuer neither sits nor lies.
pub fn pursue_near(
    pursued: Option<&Pursued>,
    had_target: bool,
    is_upright: bool,
    reason: Reason<'_>,
    seconds: f32,
    persistence: &Persistence,
    pursuer: &mut impl Pursuer,
) {
    /// Who is farther away than that, squared, is followed.
    const FAR: f32 = 250_000.0;

    if !had_target {
        pursuer.act(Deed::FindTarget);
    }
    let Some(pursued) = pursued else { return };
    if pursued.is_person && pursued.is_settled {
        pursuer.act(Deed::StopAlarm);
        return;
    }
    if pursued.distance_squared > FAR {
        pursuer.act(Deed::Pursue);
        return;
    }
    if is_upright {
        pursuer.act(Deed::TurnTo(pursued.position));
    }
    if !pursued.is_person {
        return;
    }
    match reason {
        Reason::Trespass { eviction, is_forbidden_room, have_guards_responded } => {
            let is_strict = is_forbidden_room || eviction.patience == 0;
            let is_enough = eviction.warnings > eviction.patience && eviction.until_warning <= 0.0;
            if is_strict || is_enough {
                pursuer.act(Deed::Notice(pursued.reference));
                if eviction.crime.is_none() {
                    pursuer.act(Deed::ReportTrespass(pursued.reference));
                } else if !have_guards_responded {
                    pursuer.act(Deed::Fight(pursued.reference));
                }
                eviction.until_warning += persistence.after_warning;
            } else if eviction.until_warning <= 0.0 {
                pursuer.act(Deed::GoOn(1));
            } else {
                eviction.until_warning -= seconds;
                if eviction.until_warning > persistence.after_warning {
                    eviction.until_warning = 0.0;
                }
                if !pursued.is_trespassing {
                    pursuer.act(Deed::GoOn(2));
                }
            }
        }
        Reason::Crime(alarm, suspect) => arrest(alarm, pursued.reference, &suspect, pursuer),
        Reason::Unknown => {}
    }
}

/// Arrests somebody, or fights them.
fn arrest(alarm: &mut Alarm, person: ReferenceKey, suspect: &Suspect, pursuer: &mut impl Pursuer) {
    // Without any crime, it counts as the first kind.
    pursuer.act(Deed::ReportArrest(person, alarm.crimes.first().map_or(0, |crime| crime.kind)));
    if !suspect.is_player || !suspect.is_free_of_debt && !suspect.is_asleep && suspect.resists {
        pursuer.act(Deed::MakeEnemy(true));
        pursuer.act(Deed::Fight(person));
    } else if suspect.is_free_of_debt {
        pursuer.act(Deed::EndInterruption);
    } else if suspect.is_asleep {
        pursuer.act(Deed::WakePlayer);
    } else if !suspect.is_seen {
        // They go on once they see each other.
    } else if alarm.talks_first || suspect.is_talked_to {
        alarm.talks_first = suspect.is_menu_open;
    } else if let Some((other, can_end)) = suspect.conversation {
        if can_end {
            pursuer.act(Deed::EndConversation(other));
        } else {
            alarm.talks_first = true;
        }
    } else if !suspect.is_menu_open {
        pursuer.act(Deed::StopTalking);
        if pursuer.begins_to_talk() && suspect.is_arrested_at_once {
            pursuer.act(Deed::MakeEnemy(false));
            pursuer.act(Deed::SettleAlarm(person));
            alarm.talks_first = true;
        }
    }
}
