//! Casting a spell, step by step.

use f4_formats::{Error, Result};
use f4_forms::{
    Any, FormId, Link,
    magic::{Casting, Delivery},
};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, time::Clock};

use super::{Mage, Moment, Plan, Plans, Progress, Source};
use crate::combat::{
    aim::{Aim, AimFlags, AimSettings, Manner, Purpose, Rank},
    board::{load_timers, save_timers},
    controller::{AimKey, KeptKey, Loaded, Saved, Thing, Things},
    weapons::Category,
};

/// What tasks need: the plans, and how things are at this moment.
#[derive(Debug)]
pub struct Turn<'a, M> {
    /// The plans for everything that has magic in it.
    pub plans: &'a mut Plans,
    /// The fighter and what is around them.
    pub moment: Moment<'a, M>,
    /// How people aim.
    pub aim_settings: &'a AimSettings,
}

/// Something with magic that the fighter has taken into their hands to use it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spell {
    source: Source,
    /// The spell, or the enchantment of a staff. Nothing if a save had one that does not exist any more.
    magic: Option<Link<Any>>,
    /// When to begin and to stop.
    plan: Option<KeptKey>,
    /// Where the fighter aims, if it goes to somebody else.
    aim: Option<AimKey>,
}

impl Spell {
    /// Prepares to use an item. Nothing if there is no magic in it.
    pub fn new(key: KeptKey, turn: &mut Turn<'_, impl Mage>) -> Option<Self> {
        let Turn { plans, moment, aim_settings } = turn;
        let item = moment.mage.item(key)?;
        let mut plan = Plan::new(key, &item, moment.mage)?;
        let charm = plan.charm(moment.mage)?;
        let magic = moment.mage.magic(charm.object)?;
        let (form, is_held) = (magic.form, magic.is_held());
        let source = if magic.is_instant { Source::Instant } else { moment.mage.source_of(charm.slot) };
        let projectile = match magic.delivery {
            Some(Delivery::Aimed) => Some(magic.projectile),
            Some(Delivery::TargetActor) => Some(None),
            Some(Delivery::Caster | Delivery::Touched | Delivery::TargetLocation) | None => None,
        };
        let aim = projectile.map(|projectile| {
            let shot = moment.mage.shot(projectile, form, source, item.max_range());
            let mut aim = Aim::shoot(shot, Rank::High, aim_settings);
            aim.purpose = Purpose::new(form.id, source as u8);
            aim.flags.set(AimFlags::OFFENSIVE, charm.category == Category::Offensive);
            aim.flags.set(AimFlags::CONTINUOUS, is_held);
            if let Manner::Shoot(shooting) = &mut aim.manner {
                let casting = &moment.rules.casting;
                shooting.inaccuracy = if is_held { casting.held_inaccuracy } else { casting.inaccuracy };
            }
            let aim = moment.mage.add_aim(aim);
            // That can change the target, so the place is looked for after it.
            plan.use_aim(aim, moment);
            moment.mage.update_aim(aim);
            aim
        });
        let plan_key = moment.mage.new_key();
        plans.insert(plan_key, plan);
        Some(Self { source, magic: Some(form), plan: Some(plan_key), aim })
    }

    /// Gives up what belongs to it.
    pub fn end(self, turn: &mut Turn<'_, impl Mage>) {
        if let Some(plan) = self.plan {
            turn.plans.remove(plan);
            turn.moment.mage.drop_key(plan);
        }
        if let Some(aim) = self.aim {
            turn.moment.mage.remove_aim(aim);
        }
    }

    /// From where it is cast.
    pub fn source(&self) -> Source {
        self.source
    }

    /// The plan for it.
    pub fn plan(&self) -> Option<KeptKey> {
        self.plan
    }

    /// Where the fighter aims for it.
    pub fn aim(&self) -> Option<AimKey> {
        self.aim
    }

    /// How long it works, which decides the task.
    pub fn casting(&self, turn: &Turn<'_, impl Mage>) -> Option<Casting> {
        let plan = turn.plans.get(self.plan?)?;
        let charm = plan.charm(turn.moment.mage)?;
        turn.moment.mage.magic(charm.object)?.casting
    }

    fn is_held(&self, turn: &Turn<'_, impl Mage>) -> bool {
        self.casting(turn) == Some(Casting::WhileHeld)
    }

    /// How likely the fighter casts it now.
    pub fn chance(&self, turn: &mut Turn<'_, impl Mage>) -> f32 {
        let Turn { plans, moment, .. } = turn;
        self.plan.and_then(|plan| plans.get_mut(plan)).map_or(0.0, |plan| plan.chance(moment))
    }

    /// How likely they cast it with both hands, which the left one begins.
    pub fn chance_for_both(&self, turn: &mut Turn<'_, impl Mage>) -> f32 {
        if self.source != Source::Left {
            return 0.0;
        }
        self.chance(turn) * turn.moment.rules.casting.both_hands
    }

    pub(super) fn progress(&self, turn: &Turn<'_, impl Mage>) -> Progress {
        turn.moment.mage.progress(self.source)
    }

    /// Whether nothing else is going on in this hand, and the plan agrees.
    pub(super) fn can_begin(&self, turn: &mut Turn<'_, impl Mage>) -> bool {
        let Turn { plans, moment, .. } = turn;
        let mage = &*moment.mage;
        mage.cast_now(self.source).is_none()
            && mage.can_cast(self.source)
            && !(self.source == Source::Right && mage.casts_with_both())
            && self.plan.and_then(|plan| plans.get_mut(plan)).is_some_and(|plan| plan.can_begin(moment))
    }

    /// Whether the target is in range, if the fighter has to aim.
    pub(super) fn is_in_range(&self, turn: &mut Turn<'_, impl Mage>) -> bool {
        self.aim.is_none_or(|aim| turn.moment.mage.is_aim_in_range(aim))
    }

    /// Whether the target is in front of the fighter, within an arc in degrees, if they have to aim.
    pub(super) fn can_hit(&self, arc: f32, turn: &mut Turn<'_, impl Mage>) -> bool {
        self.aim.is_none_or(|aim| turn.moment.mage.can_aim_hit(aim, arc))
    }

    /// Whether the fighter's group knows where the target is. That does not matter for anybody else.
    pub(super) fn is_target_known(&self, turn: &Turn<'_, impl Mage>) -> bool {
        let target = self.target(turn);
        target.is_none() || target != turn.moment.fighter.target() || turn.moment.fighter.state.target.report.is_known
    }

    fn target(&self, turn: &Turn<'_, impl Mage>) -> Option<ActorKey> {
        turn.plans.get(self.plan?)?.target(turn.moment.view())
    }

    /// Begins to cast. Says whether that worked.
    pub(super) fn cast(&self, with_both_hands: bool, turn: &mut Turn<'_, impl Mage>) -> bool {
        let Some(magic) = self.magic.filter(|_| self.progress(turn) == Progress::Idle) else { return false };
        let target = self.target(turn);
        if with_both_hands {
            return turn.moment.mage.begin_cast_with_both(target);
        }
        if self.source == Source::Instant {
            turn.moment.mage.cast_at_once(magic, target);
            return true;
        }
        let has_begun = turn.moment.mage.begin_cast(self.source, magic, target);
        if has_begun && self.is_held(turn) {
            self.begin(turn);
        }
        has_begun
    }

    /// Whether the plan says that it is enough.
    pub(super) fn must_stop(&self, turn: &mut Turn<'_, impl Mage>) -> bool {
        let Turn { plans, moment, .. } = turn;
        self.plan.and_then(|plan| plans.get_mut(plan)).is_none_or(|plan| plan.must_stop(moment))
    }

    /// Notes for the plan that a potion was taken.
    pub(super) fn note_drunk(&self, turn: &mut Turn<'_, impl Mage>) {
        let Turn { plans, moment, .. } = turn;
        if let Some(plan) = self.plan.and_then(|plan| plans.get_mut(plan)) {
            plan.begin(moment);
        }
    }

    /// Notes for the plan and the aim that it leaves the hand.
    fn begin(&self, turn: &mut Turn<'_, impl Mage>) {
        let Turn { plans, moment, .. } = turn;
        if let Some(plan) = self.plan.and_then(|plan| plans.get_mut(plan)) {
            plan.begin(moment);
        }
        if let Some(aim) = self.aim.and_then(|aim| moment.mage.aim_mut(aim)) {
            aim.begin_firing(moment.clock);
        }
    }

    /// Notes that it is ready, and gives the seconds for which the fighter holds it.
    pub(super) fn ready(&self, turn: &mut Turn<'_, impl Mage>) -> f32 {
        let moment = &mut turn.moment;
        let seconds = moment.mage.release_seconds(self.source);
        if let Some(aim) = self.aim.and_then(|aim| moment.mage.aim_mut(aim)) {
            aim.flags |= AimFlags::READY;
            if let (Manner::Shoot(shooting), Some(seconds)) = (&mut aim.manner, seconds)
                && shooting.fire_time == 0.0
            {
                shooting.fire_time = seconds;
            }
        }
        self.plan.and_then(|plan| turn.plans.get(plan)).map_or(0.0, |plan| plan.hold_time(moment))
    }

    /// Releases it.
    pub(super) fn release(&self, turn: &mut Turn<'_, impl Mage>) {
        turn.moment.mage.release(self.source);
        self.begin(turn);
    }

    /// Breaks it off, or ends what is held.
    pub(super) fn stop(&self, turn: &mut Turn<'_, impl Mage>) {
        let Turn { plans, moment, .. } = turn;
        moment.mage.interrupt(self.source);
        if let Some(plan) = self.plan.and_then(|plan| plans.get_mut(plan)) {
            plan.stop(moment);
        }
        if let Some(aim) = self.aim.and_then(|aim| moment.mage.aim_mut(aim)) {
            aim.flags.remove(AimFlags::FIRING | AimFlags::READY);
        }
    }

    /// Whether both hands have the same spell, and the fighter can pay for both.
    pub(super) fn is_for_both(&self, turn: &Turn<'_, impl Mage>) -> bool {
        self.is_in_both(turn) && self.can_pay_for_both(turn)
    }

    /// Whether both hands have the same spell.
    pub(super) fn is_in_both(&self, turn: &Turn<'_, impl Mage>) -> bool {
        self.magic.is_some_and(|magic| turn.moment.mage.has_in_right_hand(magic))
    }

    fn can_pay_for_both(&self, turn: &Turn<'_, impl Mage>) -> bool {
        let mage = &*turn.moment.mage;
        let charm = self.plan.and_then(|plan| turn.plans.get(plan)).and_then(|plan| plan.charm(mage));
        let Some(charm) = charm else { return false };
        let is_casting = mage.cast_now(self.source).is_some();
        let cost = if is_casting { mage.cost_now(self.source) } else { mage.cost(charm.object) };
        let cost = mage.cost_for_both(cost);
        mage.purse(charm.object, Source::Left)
            .is_none_or(|purse| mage.value(turn.moment.fighter.actor, super::view::value_of(purse)) >= cost)
    }

    /// Whether the right hand lets the left one begin with both.
    pub(super) fn is_right_hand_free(&self, turn: &Turn<'_, impl Mage>) -> bool {
        let mage = &*turn.moment.mage;
        !self.is_held(turn)
            || mage.cast_now(Source::Right).is_none()
            || mage.progress(Source::Right) == Progress::Hitting
    }

    /// Lets the right hand let go of what it has held for long enough, so that both can begin.
    pub(super) fn free_right_hand(&self, turn: &mut Turn<'_, impl Mage>) {
        let let_go = turn.moment.rules.casting.let_go;
        let is_held = self.is_held(turn);
        let mage = &mut *turn.moment.mage;
        if is_held && mage.progress(Source::Right) == Progress::Hitting && mage.held_seconds(Source::Right) > let_go {
            mage.interrupt(Source::Right);
        }
    }

    /// Writes all of it.
    pub fn save(&self, saved: &mut Saved, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        // Nothing else has timers here, as other contexts of trees do.
        save_timers(&[], clock, writer);
        writer.bytes((self.source as u32).to_le_bytes());
        writer.form(self.magic.map_or(FormId(0), |magic| magic.id));
        saved.save(self.plan.map(Thing::Kept), things, clock, writer);
        saved.save(self.aim.map(Thing::Aim), things, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(loaded: &mut Loaded, things: &mut dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        load_timers(&mut [], clock, reader)?;
        let number: u32 = reader.read()?;
        let source = Source::ALL.into_iter().find(|&source| source as u32 == number);
        let source = source.ok_or_else(|| Error::Invalid {
            // The reader of saves does not say where it is.
            position: 0,
            problem: format!("nobody casts from a source with the number {number}"),
        })?;
        let magic = Some(reader.form()?).filter(|&id| id != FormId(0)).map(Link::new);
        let plan = match loaded.load(things, clock, reader)? {
            Some(Thing::Kept(plan)) => Some(plan),
            _ => None,
        };
        let aim = match loaded.load(things, clock, reader)? {
            Some(Thing::Aim(aim)) => Some(aim),
            _ => None,
        };
        Ok(Self { source, magic, plan, aim })
    }
}
