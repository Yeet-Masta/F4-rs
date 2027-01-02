//! When to begin to cast something, and when to stop.

use f4_formats::Result;
use f4_forms::{FormId, Link, actor_value::ActorValue, magic::Casting};
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp, Timer},
};
use slotmap::SecondaryMap;

use super::{
    Charm, KnownMagic, Mage, Moment, View, With,
    view::{pause, restriction},
};
use crate::{
    combat::{
        aim::AimFlags,
        board::{keys, load_time, load_timer, save_time, save_timer},
        controller::{AimKey, Class, KeptKey, Loaded, Saved, Thing, Things},
        weapons::{Item, magic::Caster},
    },
    life::LifeState,
    values::Known,
};

/// How somebody uses one thing with magic while they have it in their hands.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    caster: Caster,
    /// The item, as saves name it.
    item: Option<KeptKey>,
    /// What is in it. After loading, that is found when it is needed.
    charm: Option<Charm>,
    memory: Memory,
}

/// What somebody remembers about some magic while they use it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Memory {
    Nothing,
    Offensive {
        /// Runs until they let go of what they hold.
        cast: Timer,
        /// Runs until they cast it again.
        wait: Timer,
    },
    Ward {
        /// Runs until they stop, as nobody attacks any more.
        linger: Timer,
    },
    Restore {
        /// When they began.
        began_at: TimeStamp,
        /// How much was healed.
        total: f32,
        /// The actor value that is healed.
        value: Option<Link<ActorValue>>,
    },
    Reanimate {
        /// Where they aim.
        aim: Option<AimKey>,
        /// Who is to rise.
        target: Option<ActorKey>,
    },
}

/// The plans of one or all fighters, by the keys that saves use for them.
pub type Plans = SecondaryMap<KeptKey, Plan>;

impl Plan {
    /// A plan for an item that somebody takes into their hands. Nothing if there is no magic in it.
    pub fn new(key: KeptKey, item: &Item, mage: &impl Mage) -> Option<Self> {
        let charm = Charm::of(item)?;
        let mut plan = Self::empty(charm.magic.caster);
        plan.item = Some(key);
        plan.charm = Some(charm);
        if let Memory::Restore { value, .. } = &mut plan.memory {
            let magic = mage.magic(charm.object);
            *value = magic.and_then(|magic| charm.effect_of(&magic)).and_then(|effect| effect.value);
        }
        Some(plan)
    }

    /// A plan for nothing in particular, until a save was read.
    fn empty(caster: Caster) -> Self {
        let memory = match caster {
            Caster::Offensive => Memory::Offensive { cast: Timer::STOPPED, wait: Timer::STOPPED },
            Caster::Ward => Memory::Ward { linger: Timer::STOPPED },
            Caster::Restore => Memory::Restore { began_at: TimeStamp::NEVER, total: 0.0, value: None },
            Caster::Reanimate => Memory::Reanimate { aim: None, target: None },
            Caster::Armor
            | Caster::BoundItem
            | Caster::Chameleon
            | Caster::Cloak
            | Caster::Disarm
            | Caster::Invisibility
            | Caster::Light
            | Caster::Paralyze
            | Caster::Script
            | Caster::Stagger
            | Caster::Summon
            | Caster::TargetEffect => Memory::Nothing,
        };
        Self { caster, item: None, charm: None, memory }
    }

    /// The way in which the magic is used.
    pub fn caster(&self) -> Caster {
        self.caster
    }

    /// What has the magic in it.
    pub fn charm(&self, mage: &impl Mage) -> Option<Charm> {
        self.charm.or_else(|| Charm::of(&mage.item(self.item?)?))
    }

    /// What a save did not have, because it is in the item.
    fn with_charm<'a, M: Mage>(&mut self, mage: &'a M) -> Option<(Charm, KnownMagic<'a>)> {
        self.charm = self.charm(mage);
        let charm = self.charm?;
        Some((charm, mage.magic(charm.object)?))
    }

    /// Whom it is for. Nobody, if there is no target.
    pub fn target(&self, view: View<'_, impl Mage>) -> Option<ActorKey> {
        if let Memory::Reanimate { target, .. } = self.memory {
            return target;
        }
        let charm = self.charm(view.mage)?;
        view.target_for(&view.mage.magic(charm.object)?)
    }

    /// Takes note of the aim for it. Whoever wakes the dead chooses one of them now and aims there.
    pub fn use_aim(&mut self, key: AimKey, moment: &mut Moment<'_, impl Mage>) {
        if !matches!(self.memory, Memory::Reanimate { .. }) {
            return;
        }
        let found = self.find_dead(moment);
        self.memory = Memory::Reanimate { aim: Some(key), target: found };
        if let Some(aim) = moment.mage.aim_mut(key) {
            aim.target = found.map(Into::into);
            // Nothing that lies between both matters.
            aim.flags |= AimFlags::ALWAYS_HITS;
        }
    }

    fn find_dead(&mut self, moment: &Moment<'_, impl Mage>) -> Option<ActorKey> {
        let (charm, magic) = self.with_charm(moment.mage)?;
        moment.view().find_dead(&charm, &magic)
    }

    /// Whether the fighter should begin to cast.
    pub fn can_begin(&mut self, moment: &mut Moment<'_, impl Mage>) -> bool {
        if self.caster == Caster::Reanimate {
            return self.can_wake_somebody(moment);
        }
        let Some((charm, magic)) = self.with_charm(moment.mage) else { return false };
        let view = moment.view();
        let may_again = || restriction(self.caster).is_none_or(|key| view.may_again(key));
        let target = view.target_for(&magic);
        let can_add = || view.can_pay(&charm) && !view.is_at_work(&magic, target);
        match self.caster {
            Caster::Offensive => self.has_waited(view.clock) && view.can_pay(&charm),
            Caster::Ward => view.can_cast(&charm, &magic) && is_time_for_ward(view, &charm),
            Caster::Restore => {
                may_again() && view.can_cast(&charm, &magic) && self.is_needed(view, &charm, &magic, 0.0)
            }
            Caster::Summon => may_again() && view.can_cast_on_oneself(&charm, &magic) && view.is_time_for(&charm),
            Caster::Stagger => may_again() && can_add() && view.can_stagger(&charm, &magic),
            Caster::Disarm => may_again() && target.is_some_and(|target| can_disarm(view, &charm, target)),
            Caster::Cloak => can_add() && view.cloak_reaches(&charm, &magic),
            Caster::BoundItem => view.can_cast_on_oneself(&charm, &magic),
            Caster::TargetEffect => view.can_cast(&charm, &magic),
            // Nobody asks here whether others had enough of a script or of standing still. That was asked when the
            // magic came into the hands.
            Caster::Light
            | Caster::Invisibility
            | Caster::Chameleon
            | Caster::Armor
            | Caster::Paralyze
            | Caster::Script => can_add(),
            Caster::Reanimate => false,
        }
    }

    fn has_waited(&self, clock: Clock) -> bool {
        matches!(self.memory, Memory::Offensive { wait, .. } if wait.is_over(clock))
    }

    /// Whether there is somebody dead to wake. The one who was chosen stays so for as long as that is possible.
    fn can_wake_somebody(&mut self, moment: &mut Moment<'_, impl Mage>) -> bool {
        let Some((charm, magic)) = self.with_charm(moment.mage) else { return false };
        let view = moment.view();
        let Memory::Reanimate { aim, target } = self.memory else { return false };
        let is_ready = view.may_again(keys::MAGIC_REANIMATE)
            && view.can_pay(&charm)
            && !view.is_at_work(&magic, Some(view.fighter.actor));
        if !is_ready {
            return false;
        }
        let still_lies = |&target: &ActorKey| {
            view.mage.life(target) == LifeState::Dead
                && view.mage.is_present(target)
                && view.suits(&charm, Some(target))
        };
        if target.filter(still_lies).is_some() {
            return true;
        }
        let found = view.find_dead(&charm, &magic);
        self.memory = Memory::Reanimate { aim, target: found };
        if let Some(aim) = aim.and_then(|aim| moment.mage.aim_mut(aim)) {
            aim.target = found.map(Into::into);
        }
        found.is_some()
    }

    /// Whether the fighter should let go of what they hold.
    pub fn must_stop(&mut self, moment: &mut Moment<'_, impl Mage>) -> bool {
        let Some((charm, magic)) = self.with_charm(moment.mage) else { return true };
        let view = moment.view();
        let (mage, me, distances) = (view.mage, view.fighter.actor, &view.rules.distances);
        match self.caster {
            Caster::Offensive => matches!(self.memory, Memory::Offensive { cast, .. } if cast.is_over(view.clock)),
            Caster::Ward => self.can_lower_ward(view),
            Caster::Restore => {
                let is_needed = self.is_needed(view, &charm, &magic, view.rules.restoring.surplus);
                let has_enough = self.has_restored_enough(charm.magic.magnitude, moment);
                has_enough || !is_needed
            }
            Caster::Stagger => view.target_for(&magic).is_none_or(|target| mage.is_staggering(target)),
            Caster::Cloak => distances.cloak_end + view.cloak_reach(&charm, &magic) < view.arms.nearest,
            Caster::Light => !mage.is_searching(),
            Caster::Armor => view.fighter.target().is_none_or(|target| {
                let range = mage.range(target, me, With::Weapons);
                let reach = distances.armor_end + range;
                range <= 0.0 || mage.distance_squared(me, target) > reach * reach
            }),
            Caster::BoundItem
            | Caster::Chameleon
            | Caster::Disarm
            | Caster::Invisibility
            | Caster::Paralyze
            | Caster::Reanimate
            | Caster::Script
            | Caster::Summon
            | Caster::TargetEffect => false,
        }
    }

    /// Whether the fighter is too exhausted for a ward, or nobody has attacked them for a while.
    fn can_lower_ward(&mut self, view: View<'_, impl Mage>) -> bool {
        let Memory::Ward { linger } = &mut self.memory else { return false };
        let ward = &view.rules.ward;
        if view.mage.part(view.fighter.actor, Known::ActionPoints.link()) < ward.least_to_go_on {
            return true;
        }
        if linger.is_started() && !linger.is_over(view.clock) {
            return false;
        }
        if view.is_under_attack(true) || view.is_shot_at() {
            *linger = Timer::STOPPED;
            return false;
        }
        let has_ended = linger.is_started();
        if !has_ended {
            *linger = Timer::start(ward.linger, view.clock);
        }
        has_ended
    }

    /// Whether the fighter has held magic that heals for long enough, and now has to wait before the next time.
    fn has_restored_enough(&mut self, magnitude: f32, moment: &mut Moment<'_, impl Mage>) -> bool {
        let Memory::Restore { began_at, .. } = self.memory else { return false };
        let elapsed = began_at.elapsed(moment.clock);
        self.check_total(elapsed * magnitude, moment);
        elapsed > moment.rules.restoring.least_time && !moment.view().may_again(keys::MAGIC_RESTORE)
    }

    /// Whether whom it is for needs to be healed.
    fn is_needed(&self, view: View<'_, impl Mage>, charm: &Charm, magic: &KnownMagic<'_>, surplus: f32) -> bool {
        let Memory::Restore { value, .. } = self.memory else { return false };
        let target = view.target_for(magic);
        charm.effect_of(magic).is_some_and(|effect| view.needs_restoring(target, &effect, value, surplus))
    }

    /// Lets the fighter wait if all that they healed, and `more`, is as much as somebody gets at once.
    fn check_total(&mut self, more: f32, moment: &mut Moment<'_, impl Mage>) {
        let target = self.target(moment.view());
        let Memory::Restore { total, value, .. } = &mut self.memory else { return };
        let view = moment.view();
        let Some(target) = target.filter(|&target| !view.is_bleeding_out(target, *value)) else { return };
        let most = value.map_or(0.0, |value| {
            view.mage.base_value(target, value) * (view.part_to_restore(value) + view.rules.restoring.surplus)
        });
        if more + *total > most {
            pause_restoring(*value, moment);
            *total = 0.0;
        }
    }

    /// How likely the fighter casts it when they could.
    pub fn chance(&mut self, moment: &Moment<'_, impl Mage>) -> f32 {
        if self.caster != Caster::Offensive {
            return 1.0;
        }
        let Some((_, magic)) = self.with_charm(moment.mage) else { return 0.0 };
        let temper = moment.mage.temper();
        if magic.casting == Some(Casting::OnceStarted) {
            moment.rules.immediate.chance(&temper)
        } else {
            moment.rules.held.chance(&temper)
        }
    }

    /// For how many seconds the fighter holds it once it is ready.
    pub fn hold_time(&self, moment: &mut Moment<'_, impl Mage>) -> f32 {
        /// Most is released at once.
        const AT_ONCE: f32 = 0.01;

        if self.caster != Caster::Offensive {
            return AT_ONCE;
        }
        let (mage, me) = (&*moment.mage, moment.fighter.actor);
        let (extents, distance_squared) = self
            .target(moment.view())
            .map_or((0.0, f32::MAX), |target| (mage.extents(me, target), mage.distance_squared(me, target)));
        moment.rules.immediate.hold_time(&mage.temper(), extents, distance_squared, moment.random)
    }

    /// Notes that the fighter has cast it, or holds it from now on.
    pub fn begin(&mut self, moment: &mut Moment<'_, impl Mage>) {
        let Some((charm, magic)) = self.with_charm(moment.mage) else { return };
        let is_held = magic.is_held();
        match &mut self.memory {
            Memory::Offensive { cast, .. } if is_held => {
                let temper = moment.mage.temper();
                let seconds = moment.rules.held.cast_time(&temper, magic.charge_seconds, moment.random);
                *cast = Timer::start(seconds, moment.clock);
            }
            Memory::Restore { began_at, total, .. } => {
                *began_at = TimeStamp::now(moment.clock);
                if !is_held {
                    *total += charm.magic.magnitude;
                    self.check_total(0.0, moment);
                }
            }
            Memory::Nothing | Memory::Offensive { .. } | Memory::Ward { .. } | Memory::Reanimate { .. } => {}
        }
    }

    /// Notes that the fighter has stopped.
    pub fn stop(&mut self, moment: &mut Moment<'_, impl Mage>) {
        let Some((charm, magic)) = self.with_charm(moment.mage) else { return };
        let is_held = magic.is_held();
        let charge_seconds = magic.charge_seconds;
        let pauses = &moment.rules.pauses;
        let seconds = match self.caster {
            Caster::Offensive => {
                let temper = moment.mage.temper();
                if let Memory::Offensive { cast, wait } = &mut self.memory
                    && cast.is_started()
                {
                    let seconds = moment.rules.held.wait(&temper, charge_seconds, moment.random);
                    *wait = Timer::start(seconds, moment.clock);
                    *cast = Timer::STOPPED;
                }
                return;
            }
            Caster::Restore => return self.stop_restoring(is_held, charm.magic.magnitude, moment),
            Caster::Summon => pauses.summon,
            Caster::Stagger => moment.random.between(pauses.least_stagger, pauses.most_stagger),
            Caster::Disarm => pauses.disarm,
            Caster::Reanimate => pauses.reanimate,
            Caster::Paralyze => pauses.paralyze,
            Caster::Script => charm.effect_of(&magic).map_or(0.0, |effect| effect.base.ai_delay),
            Caster::Armor
            | Caster::BoundItem
            | Caster::Chameleon
            | Caster::Cloak
            | Caster::Invisibility
            | Caster::Light
            | Caster::TargetEffect
            | Caster::Ward => return,
        };
        if let Some(key) = restriction(self.caster) {
            pause(&mut moment.fighter.board, key, seconds, moment.clock);
        }
    }

    fn stop_restoring(&mut self, is_held: bool, magnitude: f32, moment: &mut Moment<'_, impl Mage>) {
        let Memory::Restore { began_at, total, .. } = &mut self.memory else { return };
        if *began_at == TimeStamp::NEVER || !is_held {
            return;
        }
        *total += began_at.elapsed(moment.clock) * magnitude;
        *began_at = TimeStamp::NEVER;
        self.check_total(0.0, moment);
    }

    /// What saves have for its class.
    pub fn class(&self) -> Class {
        Class::named(self.caster.class_name())
    }

    /// A plan of a class with nothing in it, if it is the class of a plan.
    pub fn of_class(class: Class) -> Option<Self> {
        Caster::ALL.into_iter().map(Self::empty).find(|plan| plan.class() == class)
    }

    /// Writes all of it.
    pub fn save(&self, saved: &mut Saved, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        saved.save(self.item.map(Thing::Kept), things, clock, writer);
        match self.memory {
            Memory::Nothing => {}
            Memory::Offensive { cast, wait } => {
                save_timer(cast, clock, writer);
                save_timer(wait, clock, writer);
            }
            Memory::Ward { linger } => save_timer(linger, clock, writer),
            Memory::Restore { began_at, total, value } => {
                save_time(began_at, clock, writer);
                writer.bytes(total.to_le_bytes());
                writer.form(value.map_or(FormId(0), |value| value.id));
            }
            Memory::Reanimate { aim, target } => {
                saved.save(aim.map(Thing::Aim), things, clock, writer);
                writer.form(target.map_or(FormId(0), |target| things.id(target.into())));
            }
        }
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        &mut self,
        loaded: &mut Loaded,
        things: &mut dyn Things,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<()> {
        self.item = match loaded.load(things, clock, reader)? {
            Some(Thing::Kept(item)) => Some(item),
            _ => None,
        };
        self.charm = None;
        match &mut self.memory {
            Memory::Nothing => {}
            Memory::Offensive { cast, wait } => {
                *cast = load_timer(clock, reader)?;
                *wait = load_timer(clock, reader)?;
            }
            Memory::Ward { linger } => *linger = load_timer(clock, reader)?,
            Memory::Restore { began_at, total, value } => {
                *began_at = load_time(clock, reader)?;
                *total = reader.read()?;
                *value = Some(reader.form()?).filter(|&id| id != FormId(0)).map(Link::new);
            }
            Memory::Reanimate { aim, target } => {
                *aim = match loaded.load(things, clock, reader)? {
                    Some(Thing::Aim(aim)) => Some(aim),
                    _ => None,
                };
                *target = things.actor(reader.form()?);
            }
        }
        Ok(())
    }
}

impl<M: Mage> Moment<'_, M> {
    /// Notes that the fighter puts something away. Who has just healed waits a while before they do it again.
    pub fn lay_down(&mut self, item: &Item) {
        let Some(charm) = Charm::of(item).filter(|charm| charm.magic.caster == Caster::Restore) else { return };
        let magic = self.mage.magic(charm.object);
        let value = magic.and_then(|magic| charm.effect_of(&magic)).and_then(|effect| effect.value);
        pause_restoring(value, self);
    }
}

/// Lets the fighter wait until they heal again. Only health needs that.
fn pause_restoring(value: Option<Link<ActorValue>>, moment: &mut Moment<'_, impl Mage>) {
    let is_health = value == Some(Known::Health.link());
    let seconds = if is_health { moment.rules.healing.pause() } else { 0.0 };
    pause(&mut moment.fighter.board, keys::MAGIC_RESTORE, seconds, moment.clock);
}

/// Whether the fighter needs a ward now. One that lasts for long is there before anybody attacks.
fn is_time_for_ward(view: View<'_, impl Mage>, charm: &Charm) -> bool {
    match charm.magic.duration {
        duration if duration > view.rules.spans.long => view.is_target_detected(),
        duration if duration > view.rules.spans.short => view.is_engaged(),
        _ => view.is_under_attack(false) || view.is_shot_at(),
    }
}

/// Whether somebody near has a weapon that magic can take away.
fn can_disarm(view: View<'_, impl Mage>, charm: &Charm, target: ActorKey) -> bool {
    let (mage, me) = (view.mage, view.fighter.actor);
    if !mage.can_be_disarmed(target) || !view.can_pay(charm) || !view.suits(charm, Some(target)) {
        return false;
    }
    let range = view.rules.distances.disarm + mage.range(target, me, With::Items);
    let reach = range + mage.extents(me, target);
    mage.distance_squared(me, target) < reach * reach
}
