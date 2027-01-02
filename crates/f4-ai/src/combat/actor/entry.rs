//! How somebody begins to fight, how the fight goes on in each frame, and how it ends.
//!
//! Whoever wants somebody to fight calls [`enter`]. It looks whether they can, lets go of what they did so far, and then
//! [begins](begin) the fight itself. What others have to do comes out as [`Deed`]s, in the order of the original.

use f4_core::settings::settings;
use f4_forms::{Link, package::Package};
use f4_save::actor::Attention;
use f4_world::ActorKey;

use super::enmity::{Aggression, Cause, Society, should_attack};
use crate::{combat::controller::GroupId, detection::FightReaction, life::LifeState};

settings! {
    /// How fights begin and end.
    pub struct EntrySettings {
        /// How many may fight the player at once.
        most_against_player: i32 = Game("iNumberActorsInCombatPlayer", 20),
        /// Seconds after which somebody who swam puts their armor on again.
        armor_delay: f32 = Game("fReEquipArmorTime", 1.0),
        /// Seconds for which companions keep their weapon in their hands after a fight.
        weapon_kept: f32 = Game("fAITeammateKeepWeaponDrawnAfterCombatTimer", 20.0),
    }
}

/// How somebody is who might begin to fight.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Newcomer {
    /// How closely the game looks at them.
    pub attention: Attention,
    /// Whether they live.
    pub life: LifeState,
    /// Whether they are dead, count as dead, or are down and cannot be killed.
    pub is_dead: bool,
    /// Whether they go with a guard.
    pub is_arrested: bool,
    /// Whether they are alarmed by a crime.
    pub is_alarmed: bool,
    /// Whether they have a model.
    pub has_body: bool,
    /// Whether they are in a fight, even if they ignore it.
    pub is_fighting: bool,
    /// Whether they ignore fights, as their package wants it or the player lets them wait.
    pub ignores_fights: bool,
    /// How far they can strike, in game units, if their speed is 0.
    pub rooted_reach: Option<f32>,
    /// The value of their confidence.
    pub confidence: f32,
    /// Whether their race begins no fights, so that those without any courage flee.
    pub is_peaceful: bool,
    /// Whether they fight somebody who swims.
    pub fights_swimmers: bool,
    /// Whether they cannot leave the water.
    pub only_swims: bool,
    /// Whether others can ride on them.
    pub is_mount: bool,
    /// Whether they took their armor off to swim.
    pub swims_without_armor: bool,
    /// Whether the radii around them count, in which others are too close.
    pub has_radii: bool,
    /// Whether they carry out an order of the player.
    pub obeys_player: bool,
    /// Whether the faction that hears of crimes against them is an enemy of the player.
    pub faction_hates_player: bool,
    /// What they do, unless it is something that runs once.
    pub package: Option<Link<Package>>,
    /// Whether that keeps weapons out of their hands, and lets them fight all the same.
    pub has_empty_hands: bool,
}

/// What a package is for that runs once in the place of another one, as far as fights care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOnce {
    /// Using a weapon. Nobody near the player begins to fight meanwhile.
    UseWeapon,
    /// Getting up. Who ignores fights goes on with it.
    GetUp,
    /// Something that lets them stay in their furniture, and that goes on if they ignore fights. What it is for is
    /// not known: it has the number 39.
    Stay,
    /// Anything else.
    Other,
}

/// How a target is, as far as it matters for who begins to fight it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opponent {
    /// How closely the game looks at them. Nothing if they do not think.
    pub attention: Option<Attention>,
    /// Whether they swim.
    pub is_swimming: bool,
    /// The square of the distance from who wants to fight them.
    pub distance_squared: f32,
}

/// On which side somebody fights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// With this group.
    With(GroupId),
    /// Against this target, in a group of their own.
    Against(ActorKey),
}

/// Something that others have to do, in the order in which it comes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Interrupts what they do with a package that their base has for the beginning of a fight.
    Interrupt(Link<Package>, Option<ActorKey>),
    /// Lets them walk again, if they were stopped.
    Walk,
    /// Breaks off what they say.
    StopTalking,
    /// Sets aside what they were about to fetch. They fetch it after the fight.
    SetErrandAside,
    /// Ends a state of alert that came from something they noticed.
    CalmDown,
    /// Goes on with the package at once, if it is one with steps.
    RunPackage,
    /// Lets the group of the player fight them too.
    FightWithPlayer,
    /// Puts on the armor that they took off to swim. It counts as put on after some seconds.
    PutArmorOn(f32),
    /// Makes them angry at the player.
    HatePlayer,
    /// Breaks off their idle animation.
    StopIdle,
    /// Ends the camera for conversations, if the player looks through it.
    EndDialogueCamera,
    /// Notes whether they began the fight themselves.
    SetAggressor(bool),
    /// Takes the best weapon into their hands.
    TakeWeapon,
    /// Gives up the order of the player that they carry out.
    DropOrder,
    /// Flees from somebody in place of a fight.
    Flee(ActorKey),
    /// Ends a package that interrupted another one.
    EndInterruption,
    /// Ends the package that runs once.
    DropRunOnce,
    /// Gets out of furniture.
    LeaveFurniture,
    /// Tells their scene that they fight.
    TellScene,
    /// Closes the menu of a conversation with the player that the fight ends.
    CloseDialogueMenu,
    /// Lets the head turn away from what the package wants them to look at.
    LookAway,
    /// Plays the animation for the beginning of a fight.
    BeginAnimation,
    /// Fights one more target.
    AddTarget(ActorKey),
    /// Drops what a dog has in its mouth.
    DropFetched,

    /// Lets one guard less arrest the player.
    LetPlayerGo,
    /// Notes that the fight ended in the middle of a scene. What that is good for is not known.
    NoteScene,
    /// Keeps the weapon in their hands for some seconds.
    KeepWeapon(f32),
    /// Is no longer a target of the group of the player.
    LeavePlayersFight,
    /// Is not in combat any more.
    LeaveCombat,
    /// Leaves the group, and everything about the fight is forgotten.
    EndFight,
    /// Is well again, as somebody whom nobody can kill.
    Recover,
    /// Tells others that the fight is over.
    AnnounceEnd,
    /// Plays the animation for the end of a fight.
    EndAnimation,
    /// Looks for another package.
    ChoosePackage,
    /// Waits before the health comes back, as after a hit.
    DelayHealing,
    /// Lets the head turn away from the target.
    LookAwayFromTarget,
    /// Shows the face that they usually have.
    RestoreFace,
    /// Takes back a flag of the body that a fight sets for those who cannot move. What it does is not known.
    FreeBody,

    /// Loses the effect of magic that calms people.
    LoseCalm,
    /// Forgets that friends hit them before.
    ForgetFriendlyHits,
    /// Stops in the middle of what they say, to say something else.
    BreakOffLine,
    /// Says that they were hit by a friend.
    Complain(ActorKey),
    /// Lets those to whom they belong know that somebody attacked them.
    ReportTrespass(ActorKey),
    /// Lets others know that they were attacked, as that may be a crime.
    ReportAttack {
        /// By whom.
        attacker: ActorKey,
        /// Whether the weapon makes it a minor one.
        is_minor: bool,
    },
    /// Gets out of furniture without the animation for it.
    GetUpAtOnce,
    /// Is in combat from now on, also if they have no fighter.
    EnterCombat,
    /// Remembers for everybody with the same base that the player attacked them.
    RememberPlayer,
    /// Lets the fighter know who hit them.
    TakeHit(ActorKey),
}

/// What the beginning and the end of a fight need from the rest of the game.
pub trait Arena: Society {
    /// How somebody is who might begin to fight.
    fn newcomer(&self, who: ActorKey) -> Newcomer;
    /// How a target is for somebody.
    fn opponent(&self, who: ActorKey, target: ActorKey) -> Opponent;
    /// The package that runs once for somebody now.
    fn run_once(&self, who: ActorKey) -> Option<RunOnce>;
    /// The package that the base of somebody has for the beginning of a fight, if its conditions are true.
    fn package_for_fights(&self, who: ActorKey) -> Option<Link<Package>>;
    /// Whether somebody is a woman.
    fn is_female(&self, who: ActorKey) -> bool;
    /// Who rides on somebody and leads them, unless it is the player.
    fn rider(&self, who: ActorKey) -> Option<ActorKey>;
    /// Everybody who sits on a mount.
    fn riders(&self, mount: ActorKey) -> Vec<ActorKey>;
    /// The group in which somebody fights.
    fn group(&self, who: ActorKey) -> Option<GroupId>;
    /// Whether the first member of a group began the fight.
    fn began_fight(&self, group: GroupId) -> bool;
    /// Whom somebody fights at the moment, out of all targets of the group.
    fn current_target(&self, who: ActorKey) -> Option<ActorKey>;
    /// How many the group of the player fights.
    fn count_against_player(&self) -> usize;
    /// Whether the player notices somebody.
    fn is_noticed_by_player(&mut self, who: ActorKey) -> bool;
    /// The scene that somebody is in, and whether it is a conversation with the player that ends with a fight.
    fn scene(&self, who: ActorKey) -> Option<bool>;

    /// Lets somebody fight on a side, and makes a [`Fighter`](crate::combat::controller::Fighter) of them if they are
    /// none. Says whether they fight.
    fn join(&mut self, who: ActorKey, side: Side) -> bool;
    /// Lets the face of somebody change, and says whether there is such an expression.
    fn show_expression(&mut self, who: ActorKey, name: &str) -> bool;
    /// Lets somebody do something else.
    fn act(&mut self, who: ActorKey, deed: Deed);
}

/// Lets somebody fight against a target, or together with an ally, if they can. Says whether they do.
pub fn enter(
    who: ActorKey,
    target: Option<ActorKey>,
    ally: Option<ActorKey>,
    arena: &mut impl Arena,
    settings: &EntrySettings,
) -> bool {
    let newcomer = arena.newcomer(who);
    match newcomer.attention {
        Attention::High => enter_close(who, &newcomer, target, ally, arena, settings),
        Attention::MiddleHigh => enter_near(who, &newcomer, target, ally, arena, settings),
        Attention::MiddleLow | Attention::Low => begin(who, target, ally, arena),
    }
}

/// Lets somebody fight whom the player can watch, and who shows it in their face.
fn enter_close(
    who: ActorKey,
    newcomer: &Newcomer,
    target: Option<ActorKey>,
    ally: Option<ActorKey>,
    arena: &mut impl Arena,
    settings: &EntrySettings,
) -> bool {
    let player = arena.player();
    let person = arena.person(who);
    if target == Some(player) && !arena.person(player).is_attacked_on_sight && person.is_guard && newcomer.is_alarmed {
        // Guards arrest the player first, unless there is more to it than the crime.
        let resists = arena.is_resisted_by_player(who) || arena.is_player_escaping();
        let is_enemy = person.begins_fights() && arena.reaction(who, player) == FightReaction::Enemy;
        if !resists && !is_enemy {
            return false;
        }
    }
    let has_entered =
        arena.run_once(who) != Some(RunOnce::UseWeapon) && enter_near(who, newcomer, target, ally, arena, settings);
    if newcomer.swims_without_armor {
        arena.act(who, Deed::PutArmorOn(settings.armor_delay));
    }
    if !has_entered {
        return false;
    }
    let is_against_player = match (target, ally) {
        (Some(target), _) => target == player,
        (None, Some(ally)) => arena.is_fighting(ally, player),
        (None, None) => false,
    };
    if is_against_player && newcomer.has_radii {
        arena.act(who, Deed::HatePlayer);
    }
    if !person.is_in_combat {
        arena.act(who, Deed::StopIdle);
    }
    show_feeling(who, "CombatAnger", arena);
    true
}

/// Shows a feeling in the face of somebody. Women have expressions of their own for some of them.
fn show_feeling(who: ActorKey, name: &str, arena: &mut impl Arena) {
    if !(arena.is_female(who) && arena.show_expression(who, &format!("Female{name}"))) {
        arena.show_expression(who, name);
    }
}

/// Lets somebody fight who is near the player.
fn enter_near(
    who: ActorKey,
    newcomer: &Newcomer,
    target: Option<ActorKey>,
    ally: Option<ActorKey>,
    arena: &mut impl Arena,
    settings: &EntrySettings,
) -> bool {
    if matches!(newcomer.life, LifeState::Restrained | LifeState::Unconscious) {
        return false;
    }
    if let Some(rider) = arena.rider(who) {
        return enter(rider, target, ally, arena, settings);
    }
    let is_shown = newcomer.attention != Attention::High || newcomer.has_body;
    let package = if newcomer.ignores_fights || !is_shown { None } else { arena.package_for_fights(who) };
    let interruption = package.filter(|&package| newcomer.package != Some(package));
    if let Some(package) = interruption {
        arena.act(who, Deed::Interrupt(package, target));
    }
    if target.is_none() && ally.is_none() {
        return false;
    }
    let opponent = target.map(|target| arena.opponent(who, target));
    if opponent.is_some_and(|it| it.attention != Some(newcomer.attention)) && !newcomer.has_body {
        return begin(who, target, ally, arena);
    }
    let player = arena.player();
    if let (Some(target), None) = (target, ally)
        && newcomer.is_fighting
        && arena.is_fighting(who, target)
    {
        return true;
    }
    let most = usize::try_from(settings.most_against_player).unwrap_or(0);
    if target == Some(player) && arena.count_against_player() >= most {
        return false;
    }
    let cannot_meet = |it: Opponent| if it.is_swimming { !newcomer.fights_swimmers } else { newcomer.only_swims };
    if opponent.is_some_and(cannot_meet) {
        return false;
    }
    arena.act(who, Deed::Walk);
    if !newcomer.is_fighting {
        arena.act(who, Deed::StopTalking);
        arena.act(who, Deed::SetErrandAside);
    }
    let has_begun = begin(who, target, ally, arena);
    if !newcomer.is_fighting && !newcomer.ignores_fights {
        arena.act(who, Deed::CalmDown);
        if newcomer.is_mount {
            for rider in arena.riders(who) {
                enter(rider, target, ally, arena, settings);
            }
        }
    }
    if has_begun && interruption.is_some() {
        arena.act(who, Deed::RunPackage);
    }
    if target == Some(player) && arena.person(who).is_in_combat && arena.is_noticed_by_player(who) {
        arena.act(who, Deed::FightWithPlayer);
    }
    has_begun
}

/// Lets somebody fight against a target, or together with an ally, wherever they are. Says whether they do.
pub fn begin(who: ActorKey, target: Option<ActorKey>, ally: Option<ActorKey>, arena: &mut impl Arena) -> bool {
    /// How many times their reach somebody attacks who cannot walk.
    const REACH_TOLERANCE: f32 = 1.25;
    let newcomer = arena.newcomer(who);
    let cannot_fight = matches!(newcomer.life, LifeState::Restrained | LifeState::Unconscious)
        || newcomer.is_dead
        || newcomer.is_arrested;
    let player = arena.player();
    if who == player || cannot_fight || target.is_some_and(|it| it == who || arena.person(it).is_dead) {
        return false;
    }
    if let Some(reach) = newcomer.rooted_reach {
        let distance_squared = target.map_or(f32::MAX, |target| arena.opponent(who, target).distance_squared);
        if distance_squared > (reach * REACH_TOLERANCE).powi(2) {
            return false;
        }
    }
    if target == Some(player) {
        arena.act(who, Deed::EndDialogueCamera);
    }
    let group = ally.and_then(|ally| arena.group(ally));
    let mut fights = true;
    if !newcomer.is_fighting {
        fights = begin_new(who, &newcomer, target, group, arena);
    } else if let Some(target) = target.filter(|&target| arena.current_target(who) != Some(target)) {
        arena.act(who, Deed::AddTarget(target));
    } else if let Some(group) = group {
        arena.join(who, Side::With(group));
    }
    if fights {
        arena.act(who, Deed::DropFetched);
    }
    fights
}

/// Lets somebody begin to fight who was in no fight so far.
fn begin_new(
    who: ActorKey,
    newcomer: &Newcomer,
    target: Option<ActorKey>,
    group: Option<GroupId>,
    arena: &mut impl Arena,
) -> bool {
    if let Some(group) = group {
        let is_aggressor = arena.began_fight(group);
        arena.act(who, Deed::SetAggressor(is_aggressor));
    } else if target.is_some_and(|target| is_attack(who, newcomer, target, arena)) {
        arena.act(who, Deed::SetAggressor(true));
    }
    if newcomer.package.is_some() && newcomer.has_empty_hands {
        arena.act(who, Deed::TakeWeapon);
    }
    if newcomer.obeys_player && target == Some(arena.player()) {
        arena.act(who, Deed::DropOrder);
    }
    let has_no_courage = || {
        let is_meek = Aggression::from_value(arena.person(who).aggression) == Aggression::None;
        newcomer.is_peaceful && is_meek && newcomer.confidence.abs() < 1.0
    };
    if let Some(target) = target.filter(|_| has_no_courage()) {
        arena.act(who, Deed::Flee(target));
        return true;
    }
    arena.act(who, Deed::EndInterruption);
    let run_once = arena.run_once(who);
    if !newcomer.ignores_fights || !matches!(run_once, Some(RunOnce::GetUp | RunOnce::Stay)) {
        arena.act(who, Deed::DropRunOnce);
    }
    if !newcomer.ignores_fights && run_once != Some(RunOnce::Stay) {
        arena.act(who, Deed::LeaveFurniture);
    }
    let side = group.map(Side::With).or(target.map(Side::Against));
    let fights = side.is_none_or(|side| arena.join(who, side));
    if arena.person(who).is_in_combat && !newcomer.ignores_fights {
        if let Some(ends_conversation) = arena.scene(who) {
            arena.act(who, Deed::TellScene);
            if ends_conversation {
                arena.act(who, Deed::CloseDialogueMenu);
            }
        }
        arena.act(who, Deed::LookAway);
        arena.act(who, Deed::BeginAnimation);
    }
    fights
}

/// Whether it is somebody's own doing if they fight a target now, and not an answer to what the target did.
fn is_attack(who: ActorKey, newcomer: &Newcomer, target: ActorKey, arena: &impl Arena) -> bool {
    let (player, other) = (arena.player(), arena.person(target));
    if other.is_attacked_on_sight {
        return false;
    }
    if target == player {
        let has_reason =
            arena.person(who).is_angry || arena.is_resisted_by_player(who) || newcomer.faction_hates_player;
        return !has_reason && should_attack(who, player, Cause::Sight, arena);
    }
    arena.opponent(who, target).attention.is_some()
        && !other.is_aggressor
        && !should_attack(target, who, Cause::Sight, arena)
}

/// How somebody is whose fight ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Leaver {
    /// Whether they have a [`Fighter`](crate::combat::controller::Fighter).
    pub is_fighting: bool,
    /// Whether they live.
    pub life: LifeState,
    /// Whether they are dead for good.
    pub is_dead: bool,
    /// Whether the game lets them think at all.
    pub thinks: bool,
    /// Whether what they do is about the player.
    pub is_after_player: bool,
    /// Whether the player can give them orders, also while they are down.
    pub takes_orders: bool,
    /// Whether they are alert already.
    pub is_alert: bool,
    /// Whether they stay down although the fight is over.
    pub stays_down: bool,
    /// Whether nobody can kill them.
    pub is_essential: bool,
    /// Whether their package interrupted another one because of the fight.
    pub was_interrupted: bool,
}

/// Lets somebody stop to fight, whatever their fight is like.
pub fn end(who: ActorKey, leaver: &Leaver, arena: &mut impl Arena, settings: &EntrySettings) {
    let person = arena.person(who);
    let is_arresting = person.is_guard && arena.is_resisted_by_player(who) && person.is_in_combat;
    if is_arresting && leaver.thinks && leaver.is_after_player {
        arena.act(who, Deed::LetPlayerGo);
    }
    if person.is_in_combat {
        if arena.scene(who).is_some() {
            arena.act(who, Deed::NoteScene);
        }
        let is_down = matches!(leaver.life, LifeState::EssentialDown | LifeState::BleedingOut);
        if leaver.thinks && leaver.takes_orders && !is_down && !leaver.is_alert {
            arena.act(who, Deed::KeepWeapon(settings.weapon_kept));
        }
    }
    arena.act(who, Deed::LeavePlayersFight);
    arena.act(who, Deed::LeaveCombat);
    if leaver.is_fighting {
        arena.act(who, Deed::EndFight);
        if !leaver.stays_down && leaver.is_essential && !leaver.is_dead {
            arena.act(who, Deed::Recover);
        }
        arena.act(who, Deed::AnnounceEnd);
        arena.act(who, Deed::EndAnimation);
        if leaver.was_interrupted {
            arena.act(who, Deed::ChoosePackage);
        }
        if leaver.thinks {
            arena.act(who, Deed::DelayHealing);
        }
    }
    if leaver.thinks {
        if !leaver.is_dead && leaver.life != LifeState::Dying {
            arena.act(who, Deed::SetAggressor(false));
        }
        arena.act(who, Deed::LookAwayFromTarget);
        arena.act(who, Deed::RestoreFace);
    }
    arena.act(who, Deed::FreeBody);
}
