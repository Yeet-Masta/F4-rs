//! All aims of all fighters, and questions about those of one fighter.

use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{Aim, AimFlags, Goal, Moment, Purpose, Surroundings};
use crate::{
    combat::controller::{AimKey, Choice},
    detection::BodyPart,
};

/// All aims, by key. Which ones a fighter has stands in [`Fighter::aims`](crate::combat::controller::Fighter::aims).
#[derive(Clone, Debug, Default)]
pub struct Aims(SlotMap<AimKey, Aim>);

impl Aims {
    /// Adds one. The caller gives the key to a fighter.
    pub fn insert(&mut self, aim: Aim) -> AimKey {
        self.0.insert(aim)
    }

    /// One of them, if it is still there.
    pub fn get(&self, key: AimKey) -> Option<&Aim> {
        self.0.get(key)
    }

    /// One of them, to change it.
    pub fn get_mut(&mut self, key: AimKey) -> Option<&mut Aim> {
        self.0.get_mut(key)
    }

    /// Takes one away, and with it what it kept its fighter from.
    pub fn remove(&mut self, key: AimKey, world: &mut impl Surroundings) -> Option<Aim> {
        let mut aim = self.0.remove(key)?;
        aim.end(world);
        Some(aim)
    }

    /// The first aim of a fighter that is for something they have in a slot, if they aim with it.
    fn for_purpose(&mut self, aims: &Choice<AimKey>, purpose: Purpose) -> Option<&mut Aim> {
        let has_it = |aim: &Aim| aim.purpose == purpose && aim.has_aim();
        let &key = aims.all().iter().find(|&&key| self.get(key).is_some_and(has_it))?;
        self.get_mut(key)
    }

    /// Where a fighter aims with something that they have in a slot.
    pub fn place_for<W: Surroundings>(
        &mut self,
        aims: &Choice<AimKey>,
        purpose: Purpose,
        moment: &mut Moment<'_, W>,
    ) -> Option<Vec3> {
        let aim = self.for_purpose(aims, purpose)?;
        aim.refresh(moment);
        Some(aim.place)
    }

    /// At whom or what a fighter aims with something that they have in a slot.
    pub fn target_for<W: Surroundings>(
        &mut self,
        aims: &Choice<AimKey>,
        purpose: Purpose,
        moment: &Moment<'_, W>,
    ) -> Option<ReferenceKey> {
        let aim = self.for_purpose(aims, purpose)?;
        aim.target.or_else(|| moment.aimer.target.map(ReferenceKey::from))
    }

    /// Notes that a fighter shot something: unless it goes on, the aim can follow the target again.
    pub fn end_shot(&mut self, aims: &Choice<AimKey>, purpose: Purpose) {
        if let Some(aim) = self.for_purpose(aims, purpose)
            && !aim.flags.contains(AimFlags::CONTINUOUS)
        {
            aim.end_firing();
        }
    }

    /// Whether the fighter could hit their target from another place: in the way of the aim that counts, or else if
    /// nothing is between both. The target is where it stands now, unless `target_place` says otherwise.
    pub fn can_hit_from<W: Surroundings>(
        &mut self,
        aims: &Choice<AimKey>,
        place: Vec3,
        stance: W::Stance,
        target_place: Option<Vec3>,
        moment: &mut Moment<'_, W>,
    ) -> bool {
        let Some(target) = moment.aimer.target.map(ReferenceKey::from) else { return false };
        let Some(target_place) = target_place.or_else(|| moment.world.place(target)) else { return false };
        let best = aims.best().and_then(|key| self.get_mut(key));
        if let Some(aim) = best.filter(|aim| aim.flags.contains(AimFlags::CHECKS)) {
            return aim.can_hit_from(place, Some(stance), Goal::TargetAt(target_place), moment);
        }
        is_line_clear(place, stance, target_place, moment)
    }
}

/// Whether nothing is between the head of the fighter, if they stood at `place`, and that of the target at
/// `target_place`.
pub fn is_line_clear<W: Surroundings>(
    place: Vec3,
    stance: W::Stance,
    target_place: Vec3,
    moment: &Moment<'_, W>,
) -> bool {
    let world = &*moment.world;
    let Some(target) = moment.aimer.target else { return false };
    let head = |who: ReferenceKey| world.spot(who, Some(BodyPart::Head));
    let from = world.head_in(stance, place).unwrap_or_else(|| head(moment.aimer.actor.into()) + place);
    world.is_clear([from, head(target.into()) + target_place])
}
