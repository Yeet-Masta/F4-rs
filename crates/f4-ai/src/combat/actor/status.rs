//! What a fight means for somebody beside the fight itself: what others see of it, when they ignore it, how they step
//! aside, and what becomes of who lies there or is being killed.

use f4_world::ActorKey;

use crate::{combat::controller::Fighter, packages::rules::flags::Flags};

/// What others can tell of somebody's fight. The numbers are those of saves and of the actor value for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FightState {
    /// They are in no fight.
    #[default]
    None,
    /// They fight.
    Fighting,
    /// They look for somebody whom they fight.
    Searching,
}

impl FightState {
    /// The state of somebody. `is_searching` says whether their group searches, if they have any.
    pub fn of(is_in_combat: bool, is_searching: bool) -> Self {
        match (is_in_combat, is_searching) {
            (false, _) => Self::None,
            (true, false) => Self::Fighting,
            (true, true) => Self::Searching,
        }
    }

    /// The actor value that scripts and conditions see after somebody came into this state. `now` is what it is. It
    /// never gets lower here, and nothing happens to it when a fight ends.
    pub fn shown_value(self, now: f32) -> Option<f32> {
        let least = match self {
            Self::None => return None,
            Self::Searching => 1.0,
            Self::Fighting => 2.0,
        };
        // What is no number becomes one.
        Some(if now > least { now } else { least })
    }
}

/// Whether somebody is in a fight: they have a fighter who knows of it. The player asks their group instead.
pub fn is_in_combat(fighter: Option<&Fighter>) -> bool {
    fighter.is_some_and(|fighter| !fighter.is_inactive())
}

/// Whether somebody is in a fight and does not ignore it.
pub fn is_in_active_combat(is_in_combat: bool, ignores_fights: bool) -> bool {
    is_in_combat && !ignores_fights
}

/// What decides whether somebody ignores all fights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Duties {
    /// What they do at the moment says so: the flags as they are now, and as the package has them.
    pub running: Option<[Flags; 2]>,
    /// Whether that is a command of the player.
    pub is_commanded: bool,
    /// The flags of what they are about to do.
    pub next: Option<Flags>,
    /// The actor value of those whom the player told to wait.
    pub waits_for_player: f32,
}

impl Duties {
    /// Whether they ignore fights.
    pub fn ignore_fights(&self) -> bool {
        let ignores = |flags: Flags| flags.contains(Flags::IGNORES_COMBAT);
        let is_told = match (self.running, self.next) {
            // A command counts as it was given, whatever became of its flags.
            (Some([now, given]), _) => ignores(now) || self.is_commanded && ignores(given),
            (None, next) => next.is_some_and(ignores),
        };
        is_told || self.waits_for_player > 0.0
    }
}

/// What has to be done if somebody begins or stops to ignore fights. Without a fight nothing has to be, and the
/// animations for both are only for who is in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoringChange {
    /// Their fight is [paused](Fighter::pause).
    Pauses,
    /// It [goes on](Fighter::resume).
    Resumes,
}

impl IgnoringChange {
    /// What changes, if anything does.
    pub fn of(ignored: bool, ignores: bool) -> Option<Self> {
        match (ignored, ignores) {
            (false, true) => Some(Self::Pauses),
            (true, false) => Some(Self::Resumes),
            _ => None,
        }
    }
}

/// Whose factions say whether somebody is a combatant, which are those of a faction whose members may fight each other:
/// the player's for their companions, and for others those of whoever commands them. Nobody's if that one is gone.
///
/// `commander` is there for who is commanded, and has nobody in it if the commander is gone.
pub fn speaks_for(
    who: ActorKey,
    is_companion: bool,
    commander: Option<Option<ActorKey>>,
    player: ActorKey,
) -> Option<ActorKey> {
    if is_companion { Some(player) } else { commander.unwrap_or(Some(who)) }
}

/// Whether all whom a group fights are combatants. `targets` are those who are still there, and `count` is how many
/// the group has.
pub fn fights_only_combatants(
    count: usize,
    targets: impl IntoIterator<Item = ActorKey>,
    is_combatant: impl FnMut(ActorKey) -> bool,
) -> bool {
    count != 0 && targets.into_iter().all(is_combatant)
}

/// What can say how somebody fights. The first one that is there counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Styles<S> {
    /// What a script gave them.
    pub own: Option<S>,
    /// That of power armor, if they are in it.
    pub armor: Option<S>,
    /// That of the package that runs.
    pub package: Option<S>,
    /// That of their record.
    pub base: Option<S>,
}

impl<S> Styles<S> {
    /// How they fight.
    pub fn chosen(self) -> Option<S> {
        self.own.or(self.armor).or(self.package).or(self.base)
    }
}

/// What matters when somebody is in the way of somebody else who walks into them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is asked for by itself")]
pub struct Bumped {
    /// Whether they are near enough to the player to do everything.
    pub is_near: bool,
    /// Whether they are in a scene.
    pub is_in_scene: bool,
    /// Whether they run.
    pub is_running: bool,
    /// Whether nothing touches them.
    pub is_ghost: bool,
    /// Whether they are in a fight.
    pub is_in_combat: bool,
    /// Whether the other one is still there.
    pub is_other_there: bool,
    /// Whether they follow the player.
    pub follows_player: bool,
    /// Whether their race is a large one, and they are not in power armor.
    pub is_large: bool,
    /// Whether the other one moves.
    pub is_other_moving: bool,
    /// Whether they move themselves.
    pub is_moving: bool,
}

/// What somebody does who is bumped into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bump {
    /// They care for it.
    Responds,
    /// They do nothing for now.
    Waits,
    /// They do nothing, and forget how long somebody has been pushing.
    Forgets,
}

impl Bumped {
    /// What they do.
    pub fn response(&self) -> Bump {
        let is_busy = self.is_in_scene || self.is_running || self.is_ghost || self.is_in_combat;
        if !self.is_near || is_busy || !self.is_other_there || self.is_large && !self.follows_player {
            Bump::Forgets
        } else if self.is_other_moving || !self.is_moving {
            Bump::Responds
        } else {
            Bump::Waits
        }
    }
}

/// Whether somebody who may not get up by themselves gets all their health back at once, as that is over.
///
/// `was_kept` and `is_kept` say whether they are kept down, before and now.
pub fn recovers_at_once(was_kept: bool, is_kept: bool, is_in_combat: bool, is_essential: bool, is_dead: bool) -> bool {
    was_kept && !is_kept && !is_in_combat && is_essential && !is_dead
}

/// Lets somebody watch a fight of somebody else, whom they see as a danger from then on.
///
/// `watches` says whether they do so already, and is asked again after `begin`, as not everybody can.
pub fn watch_fight<W>(
    world: &mut W,
    spectator: ActorKey,
    fighter: ActorKey,
    watches: impl Fn(&W) -> bool,
    begin: impl FnOnce(&mut W),
    add_danger: impl FnOnce(&mut W),
) {
    if spectator == fighter {
        return;
    }
    if !watches(world) {
        begin(world);
    }
    if watches(world) {
        add_danger(world);
    }
}

/// Who learns that somebody is dead: everybody who fights, but for the player.
pub fn witnesses(fighters: impl IntoIterator<Item = ActorKey>, player: ActorKey) -> impl Iterator<Item = ActorKey> {
    fighters.into_iter().filter(move |&fighter| fighter != player)
}

#[cfg(test)]
mod tests {
    use super::{Bump, Bumped, Duties, FightState, fights_only_combatants};
    use crate::packages::rules::flags::Flags;
    use f4_world::ActorKey;

    #[test]
    fn the_shown_value_never_gets_lower() {
        assert_eq!(FightState::None.shown_value(2.0), None);
        assert_eq!(FightState::Fighting.shown_value(0.0), Some(2.0));
        assert_eq!(FightState::Searching.shown_value(0.0), Some(1.0));
        assert_eq!(FightState::Searching.shown_value(2.0), Some(2.0));
    }

    #[test]
    fn a_command_counts_as_it_was_given() {
        let running = Some([Flags::empty(), Flags::IGNORES_COMBAT]);
        assert!(!Duties { running, ..Duties::default() }.ignore_fights());
        assert!(Duties { running, is_commanded: true, ..Duties::default() }.ignore_fights());
        assert!(Duties { waits_for_player: 1.0, ..Duties::default() }.ignore_fights());
    }

    #[test]
    fn who_is_busy_does_not_make_way() {
        let idle = Bumped { is_near: true, is_other_there: true, ..Bumped::default() };
        assert_eq!(idle.response(), Bump::Responds);
        assert_eq!(Bumped { is_moving: true, ..idle }.response(), Bump::Waits);
        assert_eq!(Bumped { is_in_combat: true, ..idle }.response(), Bump::Forgets);
    }

    #[test]
    fn a_group_without_targets_fights_nobody() {
        let gone = [ActorKey::default(); 0];
        assert!(!fights_only_combatants(0, gone, |_| true));
        // Those who are gone do not count.
        assert!(fights_only_combatants(1, gone, |_| false));
    }
}
