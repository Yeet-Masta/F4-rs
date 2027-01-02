//! What somebody in a fight does with their hands: they shoot, throw, strike, block, and take something else.
//!
//! The [trees](super::tree) decide what is done next, and this is what happens then. A [`Task`] is something that a tree
//! does, and a [`Question`] something that it asks. [`Task::from_words`] and [`Question::from_words`] find them by the
//! names that the [outlines](super::tree::outline) have.
//!
//! - [`Task::Hand`] is around everything else: it knows which item belongs into one place of the hands.
//! - Then follow the contexts of what is in that place: a [gun](GunContext), a [bow](BowContext), something to
//!   [throw](ThrowContext), or something to [strike](StrikeContext) or block with. They make the
//!   [aims](super::aim) for it.
//! - Below these are the tasks that use it, which each have a [`Memory`] of their own.
//!
//! Who hits whom is not decided here. Everything that is known of the fighter, and everything that they do, goes
//! through a [`Combatant`]. Whoever puts all trees together implements [`Mind`] for an enum of all tasks, and passes
//! those of this module on.

mod afar;
mod aims;
mod blocks;
mod bows;
mod combatant;
mod guns;
mod hands;
mod save;
mod strikes;
#[cfg(test)]
mod tests;
mod throws;

use f4_core::{
    name::Name,
    random::Random,
    settings::{Settings, Source, Value},
};
use f4_world::time::{Clock, TimeStamp, Timer};

pub use self::{
    afar::FarFightSettings,
    blocks::{BlockSettings, Blocking, BlockingDanger},
    bows::{BowContext, BowSettings, BowShot},
    combatant::{AttackState, ClipHit, Combatant, CoverCall, EquipIndex, GunState, Shuffle, StrikeClip},
    guns::{Burst, ChargedShot, GunContext, GunSettings, HiddenReload, Shots},
    hands::HandContext,
    save::Archive,
    strikes::{Blow, Strike, StrikeContext, StrikeSettings, Striking},
    throws::{GrenadeSettings, Missile, ThrowContext, ThrowSettings},
};
use super::{
    aim::AimSettings,
    controller::{AimKey, PathKey, Stance},
    events::{Event, Motion, PathState},
    formulas::{
        guns::{Gunfire, Reloading},
        melee::{self, Bashing, MeleeAttack},
        ranged::{BowAttack, CloseShooting, Throwing},
    },
    state::Engagement,
    tree::{
        Here, Holds, Mind, Next, Priority,
        outline::{Given, Words},
    },
    weapons::Item,
};

/// The thread of a tree that has this may move the legs.
const LEGS: &str = "Movement";

/// All settings about attacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How people use guns.
    pub guns: GunSettings,
    /// How people use bows.
    pub bows: BowSettings,
    /// When people throw grenades.
    pub grenades: GrenadeSettings,
    /// When people throw weapons.
    pub throws: ThrowSettings,
    /// How people strike.
    pub strikes: StrikeSettings,
    /// How people block.
    pub blocks: BlockSettings,
    /// How people fight far from the player.
    pub far_fights: FarFightSettings,
    /// How people aim.
    pub aims: AimSettings,
    /// When somebody really fights their target.
    pub engagement: Engagement,
    /// How often and for how long people shoot.
    pub gunfire: Gunfire,
    /// How much bolder shooters are near the target.
    pub close_shooting: CloseShooting,
    /// Where people load their guns.
    pub reloading: Reloading,
    /// How often and for how long people draw bows.
    pub bow_attack: BowAttack,
    /// How often people throw something.
    pub throwing: Throwing,
    /// How often people strike.
    pub melee: MeleeAttack,
    /// How often and for how long people block.
    pub blocking: melee::Blocking,
    /// How often people strike with shields and guns.
    pub bashing: Bashing,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        let Self {
            guns,
            bows,
            grenades,
            throws,
            strikes,
            blocks,
            far_fights,
            aims,
            engagement,
            gunfire,
            close_shooting,
            reloading,
            bow_attack,
            throwing,
            melee,
            blocking,
            bashing,
        } = self;
        guns.visit(visit);
        bows.visit(visit);
        grenades.visit(visit);
        throws.visit(visit);
        strikes.visit(visit);
        blocks.visit(visit);
        far_fights.visit(visit);
        aims.visit(visit);
        engagement.visit(visit);
        gunfire.visit(visit);
        close_shooting.visit(visit);
        reloading.visit(visit);
        bow_attack.visit(visit);
        throwing.visit(visit);
        melee.visit(visit);
        blocking.visit(visit);
        bashing.visit(visit);
    }
}

/// Something that a tree lets somebody do with their hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Task {
    /// Around everything that is done with one place of the hands. Which one is the place of the thread among those
    /// that were started at the same time.
    Hand,
    /// Around everything that is done with a gun.
    Gun,
    /// Around everything that is done with a bow.
    Bow,
    /// Around everything that is done with something to throw.
    Throwing(Missile),
    /// Around everything that is done with something to strike or block with.
    Strikes(Blow),

    /// Takes the item into the hands.
    Take,
    /// Gets the spell ready.
    ReadySpell,

    /// Shoots once after the other.
    Shoot {
        /// Whether that is covering fire.
        covers: bool,
    },
    /// Shoots bursts.
    ShootBurst {
        /// Whether that is covering fire.
        covers: bool,
    },
    /// Charges the gun, and shoots.
    ShootCharged {
        /// Whether that is covering fire.
        covers: bool,
    },
    /// Loads the gun.
    Reload,
    /// Loads the gun where the target does not see it.
    ReloadHidden,
    /// Shoots with the bow.
    ShootBow,

    /// Throws something at the target.
    Throw,
    /// Throws a grenade to where the target hides.
    FlushTarget,
    /// Throws a grenade at several targets.
    ThrowAtGroup,

    /// Strikes.
    Strike,
    /// Strikes specially.
    StrikeSpecially,
    /// Strikes at another target than the current one.
    StrikeOther,
    /// Blocks a blow that is on its way.
    BlockBlow,
    /// Blocks for a while.
    Block,
    /// Blocks something dangerous.
    BlockDanger,
    /// Strikes with what one blocks with.
    Bash,
    /// Blocks at the right moment.
    Parry,

    /// Hurts the target in a fight that nobody sees.
    AttackFar,
    /// Goes to the target in a fight that nobody sees.
    Pursue,
}

impl Task {
    /// The task that the original's name stands for, if it is one of these.
    pub fn from_words(words: &Words) -> Option<Self> {
        Some(match (words.name, words.given.as_slice()) {
            ("EquipContext", _) => Self::Hand,
            ("ContextGun", _) => Self::Gun,
            ("ContextBow", _) => Self::Bow,
            ("ContextGrenade", _) => Self::Throwing(Missile::Grenade),
            ("ContextThrow", _) => Self::Throwing(Missile::Weapon),
            ("ContextMelee", [_, Given::Count(0)]) => Self::Strikes(Blow::Weapon),
            ("ContextBlock", [_, Given::Count(1)]) => Self::Strikes(Blow::Bash),
            ("EquipObject" | "EquipRangedWeapon", _) => Self::Take,
            ("EquipSpell", _) => Self::ReadySpell,
            ("GunFire", _) => Self::Shoot { covers: false },
            ("GunSuppressiveFire", _) => Self::Shoot { covers: true },
            ("GunBurstFire", _) => Self::ShootBurst { covers: false },
            ("GunSuppressiveBurstFire", _) => Self::ShootBurst { covers: true },
            ("GunFireCharge", _) => Self::ShootCharged { covers: false },
            ("GunSuppressiveFireCharge", _) => Self::ShootCharged { covers: true },
            ("GunReload", _) => Self::Reload,
            ("GunReloadBehindCover", _) => Self::ReloadHidden,
            ("BowAttack", _) => Self::ShootBow,
            ("GrenadeThrow" | "Throw", _) => Self::Throw,
            ("GrenadeFlushTarget", _) => Self::FlushTarget,
            ("GrenadeThrowAtGroup", _) => Self::ThrowAtGroup,
            ("Attack", _) => Self::Strike,
            ("SpecialAttack", _) => Self::StrikeSpecially,
            ("RetargetAttack", _) => Self::StrikeOther,
            ("BlockAttack", _) => Self::BlockBlow,
            ("Block", _) => Self::Block,
            ("BlockThreat", _) => Self::BlockDanger,
            ("Bash", _) => Self::Bash,
            ("Parry", _) => Self::Parry,
            ("AttackLow", _) => Self::AttackFar,
            ("PursueTarget", _) => Self::Pursue,
            _ => return None,
        })
    }
}

/// Something that a tree asks about somebody's hands. What gives a chance or another number is for
/// [`amount`](Self::amount), a whole number for [`choice`](Self::choice), and all else for [`test`](Self::test).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// Whether something else belongs into the place than what is there.
    HasItemChanged,
    /// Whether it is time to take the item.
    CanTakeItem,
    /// Notes that the item is there, and says yes.
    NoteItem,
    /// What kind of thing the item is, as a number of [`outline::item`](super::tree::outline::item).
    ItemKind,
    /// What kind of weapon the item is, as a number of [`outline::weapon`](super::tree::outline::weapon).
    WeaponKind,

    /// How the gun shoots: 0 for single shots, 1 for bursts, and 2 if it is charged first.
    FireKind,
    /// How likely somebody shoots.
    GunChance,
    /// Whether the gun should be loaded.
    ShouldReload,
    /// How likely somebody loads it where the target does not see them.
    HiddenReloadChance,
    /// How likely somebody shoots with the bow.
    BowChance,
    /// How likely somebody throws what they have.
    ThrowChance,
    /// Whether somebody is still on the way to the target.
    IsAdvancing,

    /// Whether somebody can strike now.
    CanStrike,
    /// How likely somebody strikes.
    StrikeChance,
    /// How likely somebody strikes specially.
    SpecialChance,
    /// How likely somebody strikes at another target.
    OtherTargetChance,
    /// Whether somebody parries, and does not block.
    ShouldParry,
    /// How likely somebody blocks a blow.
    BlockBlowChance,
    /// How likely somebody blocks for a while.
    BlockChance,
    /// How likely somebody blocks something dangerous.
    BlockDangerChance,
    /// How likely somebody parries.
    ParryChance,
    /// How likely somebody strikes with what they block with, to protect themselves.
    BashChance,
    /// The same as an attack.
    OffensiveBashChance,

    /// Whether the group has lost the target.
    IsTargetLost,
    /// The square of the distance from the target.
    TargetDistanceSquared,
}

impl Question {
    /// The question that the original's name stands for, if it is one of these.
    pub fn from_words(words: &Words) -> Option<Self> {
        Some(match words.name {
            "EquipContext::CheckEquipmentChanged" => Self::HasItemChanged,
            "EquipContext::CanEquipItem" => Self::CanTakeItem,
            "EquipContext::EquipItem" => Self::NoteItem,
            "EquipContext::GetEquipmentType" => Self::ItemKind,
            "GetWeaponType" => Self::WeaponKind,
            "ContextGun::GetAttackType" => Self::FireKind,
            "CombatAIFormulas::CalcRangedGunAttackChance" => Self::GunChance,
            "ContextGun::CheckShouldReload" => Self::ShouldReload,
            "CombatAIFormulas::CalcRangedGunReloadBehindCoverChance" => Self::HiddenReloadChance,
            "CombatAIFormulas::CalcRangedBowAttackChance" => Self::BowChance,
            "ContextGrenade::CalcThrowChance" | "ContextThrow::CalcThrowChance" => Self::ThrowChance,
            "IsActorAdvancing" => Self::IsAdvancing,
            "Actor::CanMeleeAttack" => Self::CanStrike,
            "CombatAIFormulas::CalcMeleeAttackChance" => Self::StrikeChance,
            "CombatAIFormulas::CalcSpecialAttackChance" => Self::SpecialChance,
            "CombatAIFormulas::CalcMeleeRetargetAttackChance" => Self::OtherTargetChance,
            "ContextBlock::CheckShouldParry" => Self::ShouldParry,
            "CombatAIFormulas::CalcBlockAttackChance" => Self::BlockBlowChance,
            "CombatAIFormulas::CalcBlockChance" => Self::BlockChance,
            "CombatAIFormulas::CalcBlockThreatChance" => Self::BlockDangerChance,
            "CombatAIFormulas::CalcParryChance" => Self::ParryChance,
            "CombatAIFormulas::CalcBashChance" => Self::BashChance,
            "CombatAIFormulas::CalcOffensiveBashChance" => Self::OffensiveBashChance,
            "CombatState::QTargetLost" => Self::IsTargetLost,
            "CombatUtilities::CalculateDistanceSquared" => Self::TargetDistanceSquared,
            _ => return None,
        })
    }

    /// Answers yes or no.
    pub fn test<M>(self, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> bool
    where
        M: Mind<Memory: Remembers>,
    {
        let context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let mut context = context;
        let answer = match (self, &mut context) {
            (Self::HasItemChanged, Memory::Hand(hand)) => hand.has_changed(turn.who, turn.clock),
            (Self::CanTakeItem, Memory::Hand(hand)) => hand.can_take(turn.who, turn.clock),
            (Self::NoteItem, Memory::Hand(hand)) => {
                hand.note(turn);
                true
            }
            (Self::ShouldReload, Memory::Gun(gun)) => gun.should_reload(turn),
            (Self::ShouldParry, Memory::Strikes(strikes)) => strikes.should_parry(turn.who),
            (Self::IsAdvancing, _) => throws::is_advancing(turn),
            (Self::CanStrike, _) => turn.who.can_strike(),
            (Self::IsTargetLost, _) => turn.who.state().target.report.is_lost,
            _ => false,
        };
        put_back(context, here);
        answer
    }

    /// Answers with a whole number.
    pub fn choice<M>(self, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> u32
    where
        M: Mind<Memory: Remembers>,
    {
        let context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let answer = match (self, &context) {
            (Self::ItemKind, Memory::Hand(hand)) => hand.role(turn.who),
            (Self::WeaponKind, Memory::Hand(hand)) => hand.weapon_kind(turn.who),
            (Self::FireKind, Memory::Gun(gun)) => gun.fire(turn) as u32,
            _ => 0,
        };
        put_back(context, here);
        answer
    }

    /// Answers with a number.
    pub fn amount<M>(self, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> f32
    where
        M: Mind<Memory: Remembers>,
    {
        let context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let answer = match (self, &context) {
            (Self::ThrowChance, Memory::Throwing(throwing)) => throwing.chance(turn),
            (Self::TargetDistanceSquared, _) => {
                turn.who.target().map_or(f32::MAX, |target| turn.who.distance_squared(target))
            }
            _ => self.chance(turn),
        };
        put_back(context, here);
        answer
    }

    /// The chances that do not depend on a context.
    fn chance(self, turn: &Turn<'_, impl Combatant>) -> f32 {
        let (who, rules) = (&*turn.who, turn.rules);
        let (temper, style) = (who.temper(), who.style());
        let attacker = || who.attacker(turn.clock);
        match self {
            Self::GunChance => rules.gunfire.chance(turn.shooting_boldness()),
            Self::HiddenReloadChance => rules.reloading.cover_chance(&temper),
            Self::BowChance => rules.bow_attack.chance(turn.shooting_boldness(), attacker().since_attack),
            Self::StrikeChance => rules.melee.chance(&temper, &style.melee, attacker(), who.melee_target()),
            Self::SpecialChance => rules.melee.special_chance(&style.melee),
            Self::OtherTargetChance => rules.melee.retarget_chance(&temper, style, attacker()),
            Self::BlockBlowChance => rules.blocking.attack_chance(&temper, &style.melee, attacker().since_helpless),
            Self::BlockChance => {
                rules.blocking.chance(&temper, &style.melee, who.has_shield(), attacker().since_helpless)
            }
            Self::BlockDangerChance => rules.blocking.threat_chance(&temper),
            Self::ParryChance => rules.blocking.parry_chance(&temper, &style.melee, attacker().since_helpless),
            Self::BashChance => rules.bashing.chance(&temper, &style.melee, who.bash_target()),
            Self::OffensiveBashChance => rules.bashing.offensive_chance(&temper, &style.melee, who.bash_target()),
            Self::HasItemChanged
            | Self::CanTakeItem
            | Self::NoteItem
            | Self::ItemKind
            | Self::WeaponKind
            | Self::FireKind
            | Self::ShouldReload
            | Self::ThrowChance
            | Self::IsAdvancing
            | Self::CanStrike
            | Self::ShouldParry
            | Self::IsTargetLost
            | Self::TargetDistanceSquared => 0.0,
        }
    }
}

/// What a [`Task`] remembers from its start to its end.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Memory {
    /// Nothing.
    #[default]
    Nothing,
    /// What belongs into a place of the hands.
    Hand(HandContext),
    /// Somebody fights with a gun.
    Gun(GunContext),
    /// Somebody fights with a bow.
    Bow(BowContext),
    /// Somebody throws something.
    Throwing(ThrowContext),
    /// Somebody strikes or blocks.
    Strikes(Box<StrikeContext>),
    /// Single shots.
    Shots(Shots),
    /// Bursts.
    Burst(Burst),
    /// A shot with a charged gun.
    ChargedShot(ChargedShot),
    /// Loading a gun out of sight.
    HiddenReload(HiddenReload),
    /// A shot with a bow.
    BowShot(BowShot),
    /// A blow.
    Striking(Striking),
    /// Somebody blocks.
    Blocking(Blocking),
    /// Somebody blocks something dangerous.
    BlockingDanger(BlockingDanger),
    /// The way to the target.
    Pursuit(PathKey),
}

/// The memory of a whole [`Mind`], which can be that of an attack.
pub trait Remembers {
    /// What an attack remembers, if this is the memory of one.
    fn of_attack(&mut self) -> Option<&mut Memory>;
}

impl Remembers for Memory {
    fn of_attack(&mut self) -> Option<&mut Memory> {
        Some(self)
    }
}

/// Takes what the nearest context remembers, if it is one of these. It has to be [put back](put_back).
fn take_context<M: Mind<Memory: Remembers>>(here: &mut Here<'_, M>) -> Memory {
    here.context().and_then(Remembers::of_attack).map(std::mem::take).unwrap_or_default()
}

fn put_back<M: Mind<Memory: Remembers>>(context: Memory, here: &mut Here<'_, M>) {
    if let Some(place) = here.context().and_then(Remembers::of_attack) {
        *place = context;
    }
}

/// The moment in which somebody does something.
struct Turn<'a, C> {
    who: &'a mut C,
    rules: &'a Rules,
    random: &'a mut Random,
    clock: Clock,
}

impl<C: Combatant> Turn<'_, C> {
    /// Where an item is held.
    fn index_of(&self, item: &Item) -> EquipIndex {
        /// What stands for no place.
        const NOWHERE: EquipIndex = EquipIndex(u32::MAX);
        item.place.slot.and_then(|slot| self.who.index_of_slot(slot)).unwrap_or(NOWHERE)
    }

    fn can_hit(&mut self, aim: AimKey, degrees: f32) -> bool {
        self.who.can_hit(aim, degrees, self.random, self.clock)
    }

    fn is_in_range(&mut self, aim: AimKey) -> bool {
        self.who.is_in_range(aim, self.random, self.clock)
    }

    fn is_in_arc(&mut self, aim: AimKey, degrees: f32) -> bool {
        self.who.is_in_arc(aim, degrees, self.random, self.clock)
    }

    fn begin_firing(&mut self, aim: AimKey) {
        if let Some(aim) = self.who.aim_mut(aim) {
            aim.begin_firing(self.clock);
        }
    }

    fn end_firing(&mut self, aim: AimKey) {
        if let Some(aim) = self.who.aim_mut(aim) {
            aim.end_firing();
        }
    }

    /// Whether the fighter really fights their target, and does not only look for them.
    fn is_engaged(&self) -> bool {
        let (who, sight) = (&*self.who, &self.who.state().target);
        who.target().is_some_and(|target| {
            let is_in_cover = who.stance() == Stance::Cover;
            sight.is_engaged(is_in_cover, who.place_of(target), &self.rules.engagement, self.clock)
        })
    }

    /// How boldly somebody shoots.
    fn shooting_boldness(&self) -> f32 {
        self.rules.close_shooting.boldness(&self.who.temper(), Some(self.who.ranges().target.min))
    }

    /// Lets a timer run for some seconds from now on. It goes on to count from when it was started, as saves have that.
    fn extended(&self, timer: Timer, seconds: f32) -> Timer {
        // From the start of the clock, as another order of these numbers would give another sum.
        let from = Clock::default();
        let [start, _] = timer.saved(from);
        let now = TimeStamp::now(self.clock).saved(from);
        Timer::from_saved([start, now + seconds - start], from)
    }

    /// Stops a timer, which still knows when it was started.
    fn stopped(&self, timer: Timer) -> Timer {
        let [start, _] = timer.saved(self.clock);
        Timer::from_saved([start, f32::MIN], self.clock)
    }
}

impl Task {
    /// Starts what is around other tasks. Here the context still is the one around it.
    pub fn enter_context<M>(self, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> (Memory, Holds)
    where
        M: Mind<Memory: Remembers>,
    {
        if self == Self::Hand {
            let place = here.place().unwrap_or(0);
            return (Memory::Hand(HandContext::new(place, who)), Holds::Still);
        }
        let outer = take_context(here);
        let item = if let Memory::Hand(hand) = &outer { hand.item } else { None };
        put_back(outer, here);
        let Some(item) = item.and_then(|item| who.item(item)).copied() else {
            // The trees only come here for an item that somebody has taken.
            return (Memory::Nothing, Holds::NoLonger);
        };
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let memory = match self {
            Self::Gun => Memory::Gun(GunContext::new(&item, turn)),
            Self::Bow => Memory::Bow(BowContext::new(&item, turn)),
            Self::Throwing(missile) => Memory::Throwing(ThrowContext::new(missile, &item, turn)),
            Self::Strikes(blow) => Memory::Strikes(Box::new(StrikeContext::new(blow, &item, turn))),
            _ => Memory::Nothing,
        };
        if self == Self::Strikes(Blow::Bash) && !turn.who.can_act(super::aim::motion::Act::Block) {
            // As in the original, whoever cannot block waits until something else belongs into the hand.
            here.pause();
        }
        (memory, Holds::Still)
    }

    /// Brings what is around other tasks up to date.
    pub fn update_context<M: Mind>(
        self,
        memory: &mut Memory,
        rules: &Rules,
        who: &mut impl Combatant,
        here: &mut Here<'_, M>,
    ) -> Holds {
        if let Memory::Gun(gun) = memory {
            gun.update(&mut Turn { who, rules, random: &mut *here.random, clock: here.clock });
        }
        Holds::Still
    }

    /// Starts a task.
    pub fn enter<M>(self, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> (Memory, Next)
    where
        M: Mind<Memory: Remembers>,
    {
        let mut context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let result = if self == Self::ReloadHidden { None } else { Some(self.begin(&mut context, turn)) };
        put_back(context, here);
        result.unwrap_or_else(|| {
            let (memory, next) = enter_hidden_reload(rules, who, here);
            (Memory::HiddenReload(memory), next)
        })
    }

    fn begin(self, context: &mut Memory, turn: &mut Turn<'_, impl Combatant>) -> (Memory, Next) {
        let plain = |next| (Memory::Nothing, next);
        match (self, context) {
            (Self::Take, Memory::Hand(hand)) => plain(hand.take(turn)),
            (Self::ReadySpell, Memory::Hand(hand)) => plain(hand.ready_spell(turn)),

            (Self::Shoot { covers }, Memory::Gun(gun)) => {
                if covers && !gun.begin_covering(turn) {
                    return (Memory::Shots(Shots::default()), Next::Fail);
                }
                keep(Shots::enter(gun, turn), Memory::Shots)
            }
            (Self::ShootBurst { covers }, Memory::Gun(gun)) => {
                if covers && !gun.begin_covering(turn) {
                    return (Memory::Burst(Burst::default()), Next::Fail);
                }
                keep(Burst::enter(gun, turn), Memory::Burst)
            }
            (Self::ShootCharged { covers }, Memory::Gun(gun)) => {
                if covers && !gun.begin_covering(turn) {
                    return (Memory::ChargedShot(ChargedShot::default()), Next::Fail);
                }
                keep(ChargedShot::enter(gun, turn), Memory::ChargedShot)
            }
            (Self::Reload, _) => plain(guns::begin_reload(turn)),
            (Self::ShootBow, Memory::Bow(bow)) => keep(BowShot::enter(bow, turn), Memory::BowShot),

            (Self::Throw, Memory::Throwing(throwing)) => plain(throwing.throw_at_target(turn)),
            (Self::FlushTarget, Memory::Throwing(throwing)) => plain(throwing.flush_target(turn)),
            (Self::ThrowAtGroup, Memory::Throwing(throwing)) => plain(throwing.throw_at_group(turn)),

            (Self::Strike, Memory::Strikes(strikes)) => keep(Striking::enter(strikes, turn), Memory::Striking),
            (Self::StrikeOther, Memory::Strikes(strikes)) => {
                keep(Striking::enter_at_other(strikes, turn), Memory::Striking)
            }
            (Self::StrikeSpecially, Memory::Strikes(strikes)) => plain(strikes::begin_special(strikes, turn)),
            (Self::BlockBlow, _) => keep(Blocking::enter_for_blow(turn), Memory::Blocking),
            (Self::Block, _) => keep(Blocking::enter(turn), Memory::Blocking),
            (Self::BlockDanger, _) => keep(BlockingDanger::enter(turn), Memory::BlockingDanger),
            (Self::Bash, Memory::Strikes(strikes)) => plain(blocks::begin_bash(strikes, turn)),
            (Self::Parry, _) => plain(blocks::begin_parry(turn)),

            (Self::AttackFar, _) => plain(Next::Stay),
            (Self::Pursue, _) => (Memory::Pursuit(turn.who.add_path_to_target()), Next::Stay),
            _ => plain(Next::Fail),
        }
    }

    /// Goes on with a task.
    pub fn update<M>(self, memory: &mut Memory, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>) -> Next
    where
        M: Mind<Memory: Remembers>,
    {
        let is_first = here.is_first_update();
        if matches!(memory, Memory::Blocking(blocking) if blocking.is_bashing()) {
            here.forget_failure();
        }
        let mut context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        let next = match (self, memory, &mut context) {
            (Self::Take, ..) => hands::update_taking(turn),
            (Self::ReadySpell, ..) => hands::update_spell(turn),
            (_, Memory::Shots(shots), Memory::Gun(gun)) => shots.update(gun, is_first, turn),
            (_, Memory::Burst(burst), Memory::Gun(gun)) => burst.update(gun, turn),
            (_, Memory::ChargedShot(shot), Memory::Gun(gun)) => shot.update(gun, is_first, turn),
            (Self::Reload, ..) => guns::update_reload(is_first, turn),
            (_, Memory::HiddenReload(reload), _) => reload.update(turn),
            (_, Memory::BowShot(shot), Memory::Bow(bow)) => shot.update(bow, turn),
            (Self::Throw | Self::FlushTarget | Self::ThrowAtGroup, _, Memory::Throwing(throwing)) => {
                throwing.update(is_first, turn)
            }
            (_, Memory::Striking(striking), Memory::Strikes(strikes)) => striking.update(strikes, turn),
            (Self::StrikeSpecially, _, Memory::Strikes(strikes)) => strikes::update_special(strikes, turn),
            (_, Memory::Blocking(blocking), _) => blocking.update(turn),
            (_, Memory::BlockingDanger(blocking), _) => blocking.update(turn),
            (Self::Bash, ..) => blocks::update_bash(turn),
            (Self::Parry, ..) => blocks::update_parry(turn),
            (Self::AttackFar, ..) => afar::attack(turn),
            (_, &mut Memory::Pursuit(path), _) => afar::pursue(path, turn),
            _ => Next::Fail,
        };
        put_back(context, here);
        next
    }

    /// Cleans up after a task, or after what was around others.
    pub fn exit<M>(self, memory: Memory, rules: &Rules, who: &mut impl Combatant, here: &mut Here<'_, M>)
    where
        M: Mind<Memory: Remembers>,
    {
        let mut context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        match (self, memory, &mut context) {
            (Self::Gun, Memory::Gun(gun), _) => gun.exit(turn),
            (Self::Bow, Memory::Bow(bow), _) => bow.exit(turn),
            (Self::Throwing(_), Memory::Throwing(throwing), _) => throwing.exit(turn),
            (Self::Strikes(_), Memory::Strikes(strikes), _) => strikes.exit(turn),

            (_, Memory::Shots(_) | Memory::ChargedShot(_), Memory::Gun(gun)) => Shots::exit(gun, turn),
            (_, Memory::Burst(burst), Memory::Gun(gun)) => burst.exit(gun, turn),
            (_, Memory::HiddenReload(reload), _) => reload.exit(turn),
            (_, Memory::BowShot(_), Memory::Bow(bow)) => BowShot::exit(bow, turn),
            (Self::Throw | Self::FlushTarget | Self::ThrowAtGroup, _, Memory::Throwing(throwing)) => {
                throwing.finish(turn);
            }
            (_, Memory::Striking(striking), Memory::Strikes(strikes)) => striking.exit(strikes, turn),
            (_, Memory::Blocking(blocking), _) => blocking.exit(turn),
            (_, Memory::BlockingDanger(blocking), _) => blocking.exit(turn),
            (_, Memory::Pursuit(path), _) => turn.who.remove_path(path),
            _ => {}
        }
        if let Memory::Gun(gun) = &mut context
            && let Self::Shoot { covers: true }
            | Self::ShootBurst { covers: true }
            | Self::ShootCharged { covers: true } = self
        {
            gun.end_covering(turn);
        }
        put_back(context, here);
        if self == Self::ReloadHidden {
            here.give_back(Name::new(LEGS));
        }
    }

    /// Tells a task, or what is around others, what has happened.
    pub fn hear<M>(
        self,
        memory: &mut Memory,
        event: &Event,
        rules: &Rules,
        who: &mut impl Combatant,
        here: &mut Here<'_, M>,
    ) where
        M: Mind<Memory: Remembers>,
    {
        let context = take_context(here);
        let turn = &mut Turn { who, rules, random: &mut *here.random, clock: here.clock };
        match (self, memory, event, &context) {
            (
                Self::Throwing(Missile::Grenade),
                Memory::Throwing(throwing),
                Event::SuppressiveFireRequested { suppression, .. },
                _,
            ) => {
                throwing.hear_cover_call(*suppression, turn);
            }
            (Self::Reload | Self::ReloadHidden, _, Event::Animation { event, .. }, Memory::Gun(gun)) => {
                guns::reload_on(*event, gun, turn);
            }
            // The way was made for somebody who walks, and the animation has brought them elsewhere.
            (_, Memory::Striking(_), Event::MotionChanged { from, to: Motion::Steered, .. }, _)
                if *from != Motion::Steered =>
            {
                turn.who.renew_path();
            }
            _ => {}
        }
        put_back(context, here);
    }
}

/// Whether somebody is on a way, or will be.
fn is_on_way(state: PathState) -> bool {
    matches!(state, PathState::Building | PathState::Following | PathState::Retrying | PathState::Paused)
}

/// Puts what a task remembers into its variant.
fn keep<T>((memory, next): (T, Next), variant: fn(T) -> Memory) -> (Memory, Next) {
    (variant(memory), next)
}

/// Sets out to a place where the gun can be loaded, if the legs have nothing important to do.
fn enter_hidden_reload<M: Mind>(
    rules: &Rules,
    who: &mut impl Combatant,
    here: &mut Here<'_, M>,
) -> (HiddenReload, Next) {
    let legs = Name::new(LEGS);
    let fails = (HiddenReload::default(), Next::Fail);
    let turn = &mut Turn { who: &mut *who, rules, random: &mut *here.random, clock: here.clock };
    if !guns::HidingPlace::is_needed(turn) || here.priority_of(legs) > Priority::Low as u32 {
        return fails;
    }
    let turn = &mut Turn { who: &mut *who, rules, random: &mut *here.random, clock: here.clock };
    let Some(place) = guns::HidingPlace::find(turn) else { return fails };
    if !here.seize(legs) {
        return fails;
    }
    HiddenReload::enter(place, &mut Turn { who, rules, random: &mut *here.random, clock: here.clock })
}
