//! Questions about fights: who fights whom, and with what.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Link, keyword::Keyword};
use f4_world::ActorKey;

use super::{Function, Player, both, form, number, one, subject};

/// What these questions have to know.
pub trait Combat: Player {
    /// Whether somebody fights.
    fn is_in_combat(&self, actor: ActorKey) -> bool;

    /// Whether somebody is in a fight and does nothing about it, as their package wants it.
    fn ignores_combat(&self, actor: ActorKey) -> bool;

    /// How far somebody is in a fight.
    fn combat_state(&self, actor: ActorKey) -> CombatState;

    /// Those who fight together with somebody, and against whom.
    fn combat_group(&self, actor: ActorKey) -> Option<CombatGroup>;

    /// Whether somebody fights against somebody else.
    fn fights(&self, actor: ActorKey, enemy: ActorKey) -> bool;

    /// Whether somebody was attacked.
    fn was_attacked(&self, actor: ActorKey) -> bool;

    /// Whether somebody runs away.
    fn is_fleeing(&self, actor: ActorKey) -> bool;

    /// Whether somebody is an enemy of somebody else.
    fn is_hostile_to(&self, actor: ActorKey, other: ActorKey) -> bool;

    /// Whether somebody attacks somebody else when they see them.
    fn attacks_on_sight(&self, actor: ActorKey, other: ActorKey) -> bool;

    /// Whether somebody wants to help somebody who fights.
    fn wants_to_help(&self, actor: ActorKey, fighter: ActorKey) -> bool;

    /// Whether somebody kills somebody else, and does not stop when they are down.
    fn attacks_to_kill(&self, actor: ActorKey, other: ActorKey) -> bool;

    /// How strong somebody is against somebody else.
    fn strength_against(&self, actor: ActorKey, other: ActorKey) -> f32;

    /// Whether somebody has the keyword, also by their race or by what was done to them.
    fn has_keyword(&self, actor: ActorKey, keyword: Link<Keyword>) -> bool;

    /// How far an attack of somebody is with the weapon that they use.
    fn attack_stage(&self, actor: ActorKey) -> AttackStage;

    /// Whether somebody attacks with anything.
    fn is_attacking(&self, actor: ActorKey) -> bool;

    /// Whether the attack of somebody is a power attack.
    fn is_power_attacking(&self, actor: ActorKey) -> bool;

    /// Whether somebody attacks without shooting.
    fn is_melee_attacking(&self, actor: ActorKey) -> bool;

    /// The kind of the attack that somebody makes now, if they attack. Not every attack has one.
    fn attack_kind(&self, actor: ActorKey) -> Option<Option<Link<Keyword>>>;

    /// Whether somebody blocks.
    fn is_blocking(&self, actor: ActorKey) -> bool;

    /// Whether somebody wants to block.
    fn wants_to_block(&self, actor: ActorKey) -> bool;

    /// Who is near the player and hostile to them.
    fn hostiles_near_player(&self) -> Vec<ActorKey>;
}

/// How far somebody is in a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CombatState {
    /// They do not fight.
    #[default]
    Peaceful,
    /// They fight.
    Fighting,
    /// They look for an enemy whom they lost.
    Searching,
}

/// People who fight together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombatGroup {
    /// Whom they fight. One who is gone is nothing, but still counts.
    pub targets: Vec<Option<ActorKey>>,
    /// How many they are.
    pub members: u32,
}

/// How far an attack is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AttackStage {
    /// Nobody attacks.
    #[default]
    None = 0,
    /// They raise the weapon.
    Draw = 1,
    /// They swing it.
    Swing = 2,
    /// It hits.
    Hit = 3,
    /// The next attack can begin.
    NextAttack = 4,
    /// The swing ends.
    FollowThrough = 5,
    /// They bash with the weapon.
    Bash = 6,
    /// They draw a bow.
    BowDraw = 8,
    /// The arrow is on the string.
    BowAttached = 9,
    /// The bow is drawn.
    BowDrawn = 10,
    /// They let the arrow go.
    BowReleasing = 11,
    /// The arrow flies.
    BowReleased = 12,
    /// The next arrow can be drawn.
    BowNextAttack = 13,
    /// The bow goes down.
    BowFollowThrough = 14,
    /// They pull the trigger.
    Fire = 15,
    /// They shoot.
    Firing = 16,
    /// They have shot.
    Fired = 17,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Combat>(id: u16) -> Option<Function<W>> {
    Some(match id {
        0 => Function::<W>::whether("GetWantBlocking", W::wants_to_block),
        63 => Function::<W>::whether("GetAttacked", W::was_attacked),
        66 => Function::<W>::asked("GetShouldAttack", urge_to_attack).with(one(Reference)),
        289 => Function::<W>::whether_asked("IsInCombat", is_in_combat).with(one(Number)),
        323 => Function::<W>::how_much("GetCombatState", |world, actor| f32::from(world.combat_state(actor) as u8)),
        329 => Function::<W>::whether("IsFleeing", W::is_fleeing),
        416 => Function::<W>::how_much("GetGroupTargetCount", |world, actor| {
            world.combat_group(actor).map_or(0.0, |group| group.targets.len() as f32)
        }),
        477 => Function::<W>::asked("GetThreatRatio", threat_ratio).with(one(Reference)),
        513 => between("IsCombatTarget", |world, question| {
            both(world, question).is_some_and(|(actor, enemy)| world.fights(actor, enemy))
        }),
        569 => Function::<W>::whether("IsBlocking", W::is_blocking),
        574 => Function::<W>::how_much("GetAttackState", |world, actor| f32::from(world.attack_stage(actor) as u8)),
        672 => Function::<W>::whether("IsAttacking", W::is_attacking),
        673 => Function::<W>::whether("IsPowerAttacking", W::is_power_attacking),
        674 => Function::<W>::whether("IsLastHostileActor", is_last_hostile),
        678 => between("ShouldAttackKill", |world, question| {
            both(world, question).is_some_and(|(actor, other)| world.attacks_to_kill(actor, other))
        }),
        697 => Function::<W>::whether_asked("IsAttackType", is_attack_of_kind).with(one(Form)).without_subject(),
        707 => Function::<W>::whether_asked("GetCombatTargetHasKeyword", has_target_keyword).with(one(Form)),
        709 => Function::<W>::how_much("GetCombatGroupMemberCount", |world, actor| {
            world.combat_group(actor).map_or(0.0, |group| group.members as f32)
        }),
        710 => Function::<W>::whether("IsIgnoringCombat", W::ignores_combat),
        719 => between("IsHostileToActor", |world, question| {
            both(world, question).is_some_and(|(actor, other)| world.is_hostile_to(actor, other))
        }),
        795 => Function::<W>::whether("IsMeleeAttacking", W::is_melee_attacking),
        _ => return None,
    })
}

/// A function about somebody and somebody else.
const fn between<W: Combat>(name: &'static str, is_true: fn(&W, &Question<'_>) -> bool) -> Function<W> {
    Function::whether_asked(name, is_true).with(one(Reference))
}

/// If the parameter is not 0, only those count who do something in the fight.
fn is_in_combat(world: &impl Combat, question: &Question<'_>) -> bool {
    let must_take_part = number(question, 0) != 0;
    subject(world, question)
        .is_some_and(|actor| world.is_in_combat(actor) && !(must_take_part && world.ignores_combat(actor)))
}

/// Whether somebody does something about somebody else when they meet: 100 if they do, and 0 if not.
///
/// If the other one fights already, the question is whether they want to help.
fn urge_to_attack(world: &impl Combat, question: &Question<'_>) -> f32 {
    const CERTAIN: f32 = 100.0;

    let Some((actor, other)) = both(world, question) else { return 0.0 };
    let does_something = if world.is_in_combat(other) && world.combat_group(other).is_some() {
        world.wants_to_help(actor, other)
    } else {
        world.attacks_on_sight(actor, other)
    };
    if does_something { CERTAIN } else { 0.0 }
}

/// How much stronger somebody is than somebody else, as a factor.
fn threat_ratio(world: &impl Combat, question: &Question<'_>) -> f32 {
    both(world, question)
        .map_or(0.0, |(actor, other)| world.strength_against(actor, other) / world.strength_against(other, actor))
}

/// Whether nobody hostile is left near the player but this one, or nobody at all.
fn is_last_hostile(world: &impl Combat, actor: ActorKey) -> bool {
    match *world.hostiles_near_player() {
        [] => true,
        [last] => last == actor,
        _ => false,
    }
}

/// As in the original, this is also true for an attack without a kind if the condition names none.
fn is_attack_of_kind(world: &impl Combat, question: &Question<'_>) -> bool {
    subject(world, question).and_then(|actor| world.attack_kind(actor)).is_some_and(|kind| form(question, 0) == kind)
}

fn has_target_keyword(world: &impl Combat, question: &Question<'_>) -> bool {
    let Some((fighter, keyword)) = subject(world, question).zip(form(question, 0)) else { return false };
    world
        .combat_group(fighter)
        .is_some_and(|group| group.targets.into_iter().flatten().any(|target| world.has_keyword(target, keyword)))
}
