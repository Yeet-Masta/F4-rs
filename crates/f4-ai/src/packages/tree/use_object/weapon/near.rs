//! What comes before an attack: to go there, to get the weapon, and to aim.

use f4_world::ReferenceKey;

use super::{Action, Armed, AttackStep, Attacking, Deed, Fighter, Handling, Held, Order, Slot, next_target};
use crate::{
    life::{Gun, Weapon},
    packages::{
        rules::objects::ObjectKind,
        tree::{
            Outcome,
            use_object::aiming::{Aim, Step, in_the_way},
        },
    },
};

/// Whether the weapon that they want is in their hands.
enum Equipped {
    /// It is, in this slot.
    Ready(Held, Slot),
    /// It is, but there is no ammunition for it.
    NeedsAmmo,
    /// It is not.
    No,
}

/// What they attack with in this frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct Means {
    pub target: ReferenceKey,
    pub slot: Slot,
}

/// How many volleys there are, or nothing if they never end.
fn volleys(order: &Order) -> Option<i32> {
    (order.volleys > 0).then_some(order.volleys)
}

impl<T> Armed<T> {
    pub(super) fn go_on_near(
        &mut self,
        order: &Order,
        (aim, handling): (&Aim, &Handling),
        seconds: f32,
        person: &mut impl Fighter<Travel = T>,
    ) -> Outcome {
        if person.is_resting() {
            person.stand_up();
            return Outcome::Continues;
        }
        person.prepare(Step::KeepIdle);
        let slot = person.first_slot();
        self.follow_attack(person.attack_step(person.me(), slot), handling);
        self.begin(order, person);
        let Some(target) = self.choose_target(person) else { return Outcome::Failed };
        person.set_target(Some(target));
        if order.always_hits {
            person.act_for_weapon(Deed::ForceTarget(Some(target)));
        }
        person.prepare(Step::AlwaysHit(order.always_hits));
        if self.is_on_the_way(person) {
            self.attacking = Attacking::No;
            self.seconds_left = 0.0;
            return Outcome::Continues;
        }
        turn_to(target, order, aim, person);

        match self.kind {
            None | Some(ObjectKind::NoWeapon) => {}
            Some(
                kind @ (ObjectKind::Weapon | ObjectKind::Ammo | ObjectKind::MeleeWeapon | ObjectKind::RangedWeapon),
            ) => {
                if !person.has(self.object, kind) {
                    self.attacking = Attacking::No;
                    return Outcome::Failed;
                }
            }
            // It is no weapon.
            Some(_) => {
                self.attacking = Attacking::No;
                return Outcome::Continues;
            }
        }
        let (held, slot) = match self.find_equipped(person) {
            Equipped::Ready(held, slot) => (held, slot),
            Equipped::NeedsAmmo => {
                self.attacking = Attacking::No;
                return Outcome::Continues;
            }
            Equipped::No => {
                let object = self.object.or_else(|| person.carried(self.kind?));
                if object.is_some_and(|object| person.equip(object)) {
                    self.attacking = Attacking::No;
                }
                return Outcome::Continues;
            }
        };
        if held.needs_both_hands() {
            person.act_for_weapon(Deed::PutTorchAway { seconds: handling.torch });
        }
        person.prepare(Step::DoNoDamage(order.does_no_damage));
        person.act_for_weapon(Deed::PreventCombat(!order.may_fight));
        self.count_volleys(order, held, slot, person);

        let mut is_ready = self.seconds_left <= 0.0;
        if is_ready {
            if volleys(order).is_some_and(|volleys| i32::from(self.volleys_fired) >= volleys) {
                return Outcome::Succeeded;
            }
            is_ready = person.aim_at(target, order.body_part, aim.weapon.to_radians());
            if is_ready
                && order.waits_if_blocked
                && let Some(other) = in_the_way(target, aim, Some(aim.half_circle), person)
            {
                person.prepare(Step::Watch(Some(other)));
                is_ready = false;
            }
            if !is_ready {
                self.attacking = Attacking::No;
            }
        }
        if person.weapon() != Weapon::Out {
            person.prepare(Step::DrawWeapon(true));
            person.prepare(Step::BeAlert(true));
            self.attacking = Attacking::No;
            return Outcome::Continues;
        }
        if matches!(person.gun(), Gun::Relaxed | Gun::Down | Gun::Alert) {
            person.act_for_weapon(Deed::ReadyGun);
            return Outcome::Continues;
        }
        let means = Means { target, slot };
        if !is_ready {
            person.aim_at(target, order.body_part, aim.weapon.to_radians());
            self.seconds_left -= seconds;
            if self.seconds_left <= 0.0 {
                self.travel = None;
            }
        } else if held.shoots() {
            self.shoot(order, handling, held, means, person);
        } else {
            self.strike(order, handling, means, person);
        }
        Outcome::Continues
    }

    /// Follows the animation of an attack that they have begun.
    fn follow_attack(&mut self, step: AttackStep, handling: &Handling) {
        use AttackStep::{BowFollowThrough, BowNext, BowReleased, FollowThrough, Hit, Next, None as Nothing, Swing};
        let is_overdue = self.seconds_left <= 0.0;
        match (self.attacking, step) {
            (Attacking::Begun, Swing | Next | BowReleased) => {
                (self.attacking, self.seconds_left) = (Attacking::Ending, handling.animation);
            }
            (Attacking::Ending, Nothing | Hit | FollowThrough | BowNext | BowFollowThrough)
            | (Attacking::Begun, Nothing) => (self.attacking, self.seconds_left) = (Attacking::No, 0.0),
            (Attacking::Begun | Attacking::Ending, _) if is_overdue => {
                (self.attacking, self.seconds_left) = (Attacking::No, 0.0);
            }
            _ => {}
        }
    }

    /// The target of the package. If all of them are gone, they stay with the last one for as long as that is there.
    fn choose_target(&mut self, person: &mut impl Fighter<Travel = T>) -> Option<ReferenceKey> {
        let last = self.target.filter(|&target| person.presence(target).is_some());
        let target = next_target(person).or(last);
        if target.is_some() {
            self.target = target;
        }
        target
    }

    /// Goes on to the area, if they are not there yet. Returns whether they still have to.
    fn is_on_the_way(&mut self, person: &mut impl Fighter<Travel = T>) -> bool {
        let Some(area) = self.area.filter(|area| !area.contains(person.me(), person)) else { return false };
        // If there is no way, they use the weapon from where they are.
        person.travel(&area, &mut self.travel) == Outcome::Continues
    }

    /// Looks through the weapons in their hands for the one that they want.
    fn find_equipped(&self, person: &mut impl Fighter<Travel = T>) -> Equipped {
        let mut equipped = Equipped::No;
        for slot in person.slots() {
            let Some(held) = person.in_slot(slot) else { continue };
            let is_it = match self.object {
                Some(object) => held.object == object,
                None => self.kind.is_some_and(|kind| person.is_of_kind(held.object, kind)),
            };
            if held.shoots() && !person.has_ammo(slot) {
                person.choose_ammo(slot);
                if !person.has_ammo(slot) {
                    equipped = Equipped::NeedsAmmo;
                    continue;
                }
            }
            if is_it {
                return Equipped::Ready(held, slot);
            }
        }
        equipped
    }

    /// Counts volleys, and begins the next one.
    fn count_volleys(&mut self, order: &Order, held: Held, slot: Slot, person: &mut impl Fighter<Travel = T>) {
        if self.shots <= 0 {
            self.shots = if order.fires_volleys {
                let [one, other] = order.shots.map(|shots| shots.max(1));
                // The highest number never comes, as the original leaves it out too.
                person.random().integer_between(one.min(other), one.max(other)) as i16
            } else {
                1
            };
        }
        if self.shots_fired < self.shots {
            return;
        }
        // Somebody can go on forever, and the original begins again below zero as well.
        self.volleys_fired = self.volleys_fired.wrapping_add(1);
        self.shots = -1;
        self.shots_fired = 0;
        let is_last = volleys(order).is_some_and(|volleys| i32::from(self.volleys_fired) >= volleys);
        if is_last && held.is_thrown() {
            person.prepare(Step::DrawWeapon(false));
            if person.unequip(slot) {
                self.seconds_left = 0.0;
            }
        } else if order.fires_volleys {
            let [one, other] = order.pause;
            self.seconds_left = person.random().between(one.min(other), one.max(other));
            if held.shoots() {
                person.act(Action::Release, None, Slot::default());
            }
            self.attacking = Attacking::No;
        }
    }
}

/// Turns to the target, unless they fight by themselves.
fn turn_to(target: ReferenceKey, order: &Order, aim: &Aim, person: &mut impl Fighter) {
    let position = person.presence(target).map(|presence| presence.position);
    if let Some(position) = position.filter(|_| !person.is_in_active_combat()) {
        person.prepare(Step::Face { position, tolerance: aim.body.to_radians() });
        if order.watches {
            person.prepare(Step::Watch(Some(target)));
        }
    } else {
        person.prepare(Step::FaceNothing);
        person.prepare(Step::Watch(None));
    }
}
